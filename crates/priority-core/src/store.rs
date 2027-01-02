use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::time::Duration;

use rusqlite::{Connection, OptionalExtension, params};
use thiserror::Error;

use crate::activity::{ActivityLayer, ActivitySpan, PresenceState};
use crate::config::{logical_day_bounds_ms, logical_day_index};
use crate::focus::{FocusMode, FocusSession, FocusSessionId, FocusStatus};
use crate::goal::{ControlLevel, Goal, GoalGroup, GoalId, GoalKind, Schedule};
use crate::report::DailyRollup;
use crate::rule::{Attribution, MatchExpr, Rule, RuleId};

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("sqlite error: {0}")]
    Sqlite(#[from] rusqlite::Error),

    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("corrupt enum value in database for {field}: {value}")]
    InvalidEnum { field: &'static str, value: String },
}

/// Local SQLite (WAL) store using interned strings for spans and pre-aggregated daily rollups.
pub struct Store {
    conn: Connection,
}

impl Store {
    pub fn open(path: &Path) -> Result<Self, StoreError> {
        let conn = Connection::open(path)?;
        let store = Self { conn };
        store.configure_and_migrate()?;
        Ok(store)
    }

    pub fn open_in_memory() -> Result<Self, StoreError> {
        let conn = Connection::open_in_memory()?;
        let store = Self { conn };
        store.configure_and_migrate()?;
        Ok(store)
    }

    fn configure_and_migrate(&self) -> Result<(), StoreError> {
        self.conn.busy_timeout(Duration::from_secs(2))?;
        self.conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            PRAGMA synchronous = NORMAL;
            PRAGMA foreign_keys = ON;

            CREATE TABLE IF NOT EXISTS interned_strings (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                value TEXT NOT NULL UNIQUE
            );

            CREATE TABLE IF NOT EXISTS goals (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL,
                group_json TEXT NOT NULL,
                kind_json TEXT NOT NULL,
                target_mins INTEGER NOT NULL,
                min_streak_mins INTEGER,
                schedule_json TEXT NOT NULL,
                control_json TEXT NOT NULL,
                priority INTEGER NOT NULL DEFAULT 0,
                archived INTEGER NOT NULL DEFAULT 0
            );

            CREATE TABLE IF NOT EXISTS rules (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                goal_id INTEGER NOT NULL REFERENCES goals(id) ON DELETE CASCADE,
                matcher_json TEXT NOT NULL,
                attribution_json TEXT NOT NULL,
                priority INTEGER NOT NULL DEFAULT 0
            );

            CREATE TABLE IF NOT EXISTS spans (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                start_ms INTEGER NOT NULL,
                end_ms INTEGER NOT NULL,
                layer TEXT NOT NULL,
                exe_id INTEGER NOT NULL REFERENCES interned_strings(id),
                title_id INTEGER NOT NULL REFERENCES interned_strings(id),
                workspace_id INTEGER REFERENCES interned_strings(id),
                presence TEXT NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_spans_start_ms ON spans(start_ms);

            CREATE TABLE IF NOT EXISTS focus_sessions (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                goal_id INTEGER NOT NULL REFERENCES goals(id) ON DELETE CASCADE,
                mode_json TEXT NOT NULL,
                status_json TEXT NOT NULL,
                started_ms INTEGER NOT NULL,
                ended_ms INTEGER,
                note TEXT NOT NULL DEFAULT '',
                aligned_ms INTEGER NOT NULL DEFAULT 0,
                distraction_ms INTEGER NOT NULL DEFAULT 0
            );

            CREATE TABLE IF NOT EXISTS daily_rollups (
                day_index INTEGER NOT NULL,
                goal_id INTEGER NOT NULL DEFAULT 0,
                exe_id INTEGER NOT NULL REFERENCES interned_strings(id),
                total_ms INTEGER NOT NULL,
                active_ms INTEGER NOT NULL,
                passive_media_ms INTEGER NOT NULL,
                PRIMARY KEY (day_index, goal_id, exe_id)
            );

            CREATE TABLE IF NOT EXISTS app_metadata (
                exe_key TEXT PRIMARY KEY,
                exe_path TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS ignored_apps (
                exe_key TEXT PRIMARY KEY
            );

            CREATE TABLE IF NOT EXISTS app_aliases (
                exe_key TEXT PRIMARY KEY,
                alias TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS ui_prefs (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );
            ",
        )?;
        Ok(())
    }

    fn intern(&self, value: &str) -> Result<i64, StoreError> {
        self.conn.execute(
            "INSERT OR IGNORE INTO interned_strings (value) VALUES (?1)",
            params![value],
        )?;
        let id: i64 = self.conn.query_row(
            "SELECT id FROM interned_strings WHERE value = ?1",
            params![value],
            |row| row.get(0),
        )?;
        Ok(id)
    }

    pub fn insert_goal(&self, goal: &Goal) -> Result<GoalId, StoreError> {
        self.conn.execute(
            "
            INSERT INTO goals (
                name, group_json, kind_json, target_mins, min_streak_mins,
                schedule_json, control_json, priority, archived
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
            ",
            params![
                goal.name,
                serde_json::to_string(&goal.group)?,
                serde_json::to_string(&goal.kind)?,
                goal.target_mins,
                goal.min_streak_mins,
                serde_json::to_string(&goal.schedule)?,
                serde_json::to_string(&goal.control)?,
                goal.priority,
                i64::from(goal.archived),
            ],
        )?;
        Ok(GoalId(self.conn.last_insert_rowid()))
    }

    pub fn update_goal(&self, goal: &Goal) -> Result<(), StoreError> {
        self.conn.execute(
            "
            UPDATE goals
            SET name = ?1, group_json = ?2, kind_json = ?3, target_mins = ?4,
                min_streak_mins = ?5, schedule_json = ?6, control_json = ?7,
                priority = ?8, archived = ?9
            WHERE id = ?10
            ",
            params![
                goal.name,
                serde_json::to_string(&goal.group)?,
                serde_json::to_string(&goal.kind)?,
                goal.target_mins,
                goal.min_streak_mins,
                serde_json::to_string(&goal.schedule)?,
                serde_json::to_string(&goal.control)?,
                goal.priority,
                i64::from(goal.archived),
                goal.id.0,
            ],
        )?;
        Ok(())
    }

    pub fn delete_goal(&self, id: GoalId) -> Result<(), StoreError> {
        self.conn
            .execute("DELETE FROM goals WHERE id = ?1", params![id.0])?;
        Ok(())
    }

    pub fn list_goals(&self) -> Result<Vec<Goal>, StoreError> {
        let mut stmt = self.conn.prepare(
            "
            SELECT id, name, group_json, kind_json, target_mins, min_streak_mins,
                   schedule_json, control_json, priority, archived
            FROM goals
            ORDER BY priority DESC, name ASC
            ",
        )?;

        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, u32>(4)?,
                row.get::<_, Option<u32>>(5)?,
                row.get::<_, String>(6)?,
                row.get::<_, String>(7)?,
                row.get::<_, i32>(8)?,
                row.get::<_, i64>(9)?,
            ))
        })?;

        let mut goals = Vec::new();
        for row in rows {
            let (id, name, group_s, kind_s, target_mins, min_streak, sched_s, ctrl_s, prio, arch) =
                row?;
            let group: GoalGroup = serde_json::from_str(&group_s)?;
            let kind: GoalKind = serde_json::from_str(&kind_s)?;
            let schedule: Schedule = serde_json::from_str(&sched_s)?;
            let control: ControlLevel = serde_json::from_str(&ctrl_s)?;
            goals.push(Goal {
                id: GoalId(id),
                name,
                group,
                kind,
                target_mins,
                min_streak_mins: min_streak,
                schedule,
                control,
                priority: prio,
                archived: arch != 0,
            });
        }
        Ok(goals)
    }

    pub fn insert_rule(&self, rule: &Rule) -> Result<RuleId, StoreError> {
        self.conn.execute(
            "
            INSERT INTO rules (goal_id, matcher_json, attribution_json, priority)
            VALUES (?1, ?2, ?3, ?4)
            ",
            params![
                rule.goal_id.0,
                serde_json::to_string(&rule.matcher)?,
                serde_json::to_string(&rule.attribution)?,
                rule.priority,
            ],
        )?;
        Ok(RuleId(self.conn.last_insert_rowid()))
    }

    pub fn delete_rule(&self, id: RuleId) -> Result<(), StoreError> {
        self.conn
            .execute("DELETE FROM rules WHERE id = ?1", params![id.0])?;
        Ok(())
    }

    pub fn list_rules(&self) -> Result<Vec<Rule>, StoreError> {
        let mut stmt = self.conn.prepare(
            "
            SELECT id, goal_id, matcher_json, attribution_json, priority
            FROM rules
            ORDER BY priority DESC, id ASC
            ",
        )?;

        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, i32>(4)?,
            ))
        })?;

        let mut rules = Vec::new();
        for row in rows {
            let (id, goal_id, matcher_s, attr_s, priority) = row?;
            let matcher: MatchExpr = serde_json::from_str(&matcher_s)?;
            let attribution: Attribution = serde_json::from_str(&attr_s)?;
            rules.push(Rule {
                id: RuleId(id),
                goal_id: GoalId(goal_id),
                matcher,
                attribution,
                priority,
            });
        }
        Ok(rules)
    }

    pub fn insert_spans(
        &mut self,
        spans: &[ActivitySpan],
        tz_offset_secs: i64,
        rollover_hour: u8,
    ) -> Result<(), StoreError> {
        let tx = self.conn.transaction()?;
        for span in spans {
            if span.end_ms <= span.start_ms {
                continue;
            }

            let exe_id = intern_on(&tx, &span.exe)?;
            let title_id = intern_on(&tx, &span.title)?;
            let workspace_id = match span.workspace.as_deref() {
                Some(ws) => Some(intern_on(&tx, ws)?),
                None => None,
            };
            let presence = presence_to_str(span.presence);

            tx.execute(
                "
                INSERT INTO spans (
                    start_ms, end_ms, layer, exe_id, title_id, workspace_id, presence
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                ",
                params![
                    span.start_ms,
                    span.end_ms,
                    span.layer.as_str(),
                    exe_id,
                    title_id,
                    workspace_id,
                    presence,
                ],
            )?;

            let day = logical_day_index(span.start_ms, tz_offset_secs, rollover_hour);
            let dur = span.duration_ms();
            let active_ms = if span.presence == PresenceState::Active {
                dur
            } else {
                0
            };
            let media_ms = if span.presence == PresenceState::PassiveMedia {
                dur
            } else {
                0
            };

            tx.execute(
                "
                INSERT INTO daily_rollups (
                    day_index, goal_id, exe_id, total_ms, active_ms, passive_media_ms
                ) VALUES (?1, 0, ?2, ?3, ?4, ?5)
                ON CONFLICT(day_index, goal_id, exe_id) DO UPDATE SET
                    total_ms = total_ms + excluded.total_ms,
                    active_ms = active_ms + excluded.active_ms,
                    passive_media_ms = passive_media_ms + excluded.passive_media_ms
                ",
                params![day, exe_id, dur, active_ms, media_ms],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn load_spans_for_day(
        &self,
        day_index: i64,
        tz_offset_secs: i64,
        rollover_hour: u8,
    ) -> Result<Vec<ActivitySpan>, StoreError> {
        let (start_ms, end_ms) = logical_day_bounds_ms(day_index, tz_offset_secs, rollover_hour);
        self.load_spans_between(start_ms, end_ms)
    }

    pub fn seed_starter_goals(&self) -> Result<(), StoreError> {
        if !self.list_goals()?.is_empty() {
            return Ok(());
        }

        let starters = [
            (
                Goal {
                    id: GoalId(0),
                    name: "Coding".to_owned(),
                    group: GoalGroup::Build,
                    kind: GoalKind::Target,
                    target_mins: 120,
                    min_streak_mins: Some(30),
                    schedule: Schedule::default(),
                    control: ControlLevel::Gentle,
                    priority: 20,
                    archived: false,
                },
                vec!["code.exe", "cursor.exe", "windowsterminal.exe"],
            ),
            (
                Goal {
                    id: GoalId(0),
                    name: "Blender".to_owned(),
                    group: GoalGroup::Build,
                    kind: GoalKind::Target,
                    target_mins: 60,
                    min_streak_mins: Some(20),
                    schedule: Schedule::default(),
                    control: ControlLevel::Gentle,
                    priority: 15,
                    archived: false,
                },
                vec!["blender.exe"],
            ),
            (
                Goal {
                    id: GoalId(0),
                    name: "Gaming".to_owned(),
                    group: GoalGroup::Limit,
                    kind: GoalKind::Cap,
                    target_mins: 90,
                    min_streak_mins: None,
                    schedule: Schedule::default(),
                    control: ControlLevel::Confirm,
                    priority: 10,
                    archived: false,
                },
                vec![],
            ),
        ];

        for (goal, exes) in starters {
            let goal_id = self.insert_goal(&goal)?;
            for exe in exes {
                self.insert_rule(&Rule {
                    id: RuleId(0),
                    goal_id,
                    matcher: MatchExpr::ExeEquals {
                        value: exe.to_owned(),
                    },
                    attribution: Attribution::Exclusive,
                    priority: goal.priority,
                })?;
            }
        }

        Ok(())
    }

    pub fn load_spans_between(
        &self,
        start_ms: i64,
        end_ms: i64,
    ) -> Result<Vec<ActivitySpan>, StoreError> {
        let mut stmt = self.conn.prepare(
            "
            SELECT s.start_ms, s.end_ms, s.layer, e.value, t.value, w.value, s.presence
            FROM spans s
            JOIN interned_strings e ON e.id = s.exe_id
            JOIN interned_strings t ON t.id = s.title_id
            LEFT JOIN interned_strings w ON w.id = s.workspace_id
            WHERE s.start_ms >= ?1 AND s.start_ms < ?2
            ORDER BY s.start_ms ASC
            ",
        )?;

        let rows = stmt.query_map(params![start_ms, end_ms], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, Option<String>>(5)?,
                row.get::<_, String>(6)?,
            ))
        })?;

        let mut spans = Vec::new();
        for row in rows {
            let (s_ms, e_ms, layer_s, exe, title, workspace, presence_s) = row?;
            let layer = ActivityLayer::parse(&layer_s).ok_or(StoreError::InvalidEnum {
                field: "layer",
                value: layer_s,
            })?;
            let presence = parse_presence(&presence_s).ok_or(StoreError::InvalidEnum {
                field: "presence",
                value: presence_s,
            })?;
            spans.push(ActivitySpan {
                start_ms: s_ms,
                end_ms: e_ms,
                layer,
                exe,
                title,
                workspace,
                presence,
            });
        }
        Ok(spans)
    }

    pub fn load_rollups(
        &self,
        start_day: i64,
        end_day: i64,
    ) -> Result<Vec<DailyRollup>, StoreError> {
        let mut stmt = self.conn.prepare(
            "
            SELECT r.day_index, r.goal_id, e.value, r.total_ms, r.active_ms, r.passive_media_ms
            FROM daily_rollups r
            JOIN interned_strings e ON e.id = r.exe_id
            WHERE r.day_index >= ?1 AND r.day_index <= ?2
            ORDER BY r.day_index ASC, r.total_ms DESC
            ",
        )?;

        let rows = stmt.query_map(params![start_day, end_day], |row| {
            let goal_id: i64 = row.get(1)?;
            Ok(DailyRollup {
                day_index: row.get(0)?,
                goal_id: (goal_id > 0).then_some(GoalId(goal_id)),
                exe: row.get(2)?,
                total_ms: row.get(3)?,
                active_ms: row.get(4)?,
                passive_media_ms: row.get(5)?,
            })
        })?;

        let mut rollups = Vec::new();
        for row in rows {
            rollups.push(row?);
        }
        Ok(rollups)
    }

    pub fn insert_focus_session(
        &self,
        session: &FocusSession,
    ) -> Result<FocusSessionId, StoreError> {
        self.conn.execute(
            "
            INSERT INTO focus_sessions (
                goal_id, mode_json, status_json, started_ms, ended_ms,
                note, aligned_ms, distraction_ms
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
            ",
            params![
                session.goal_id.0,
                serde_json::to_string(&session.mode)?,
                serde_json::to_string(&session.status)?,
                session.started_ms,
                session.ended_ms,
                session.note,
                session.aligned_ms,
                session.distraction_ms,
            ],
        )?;
        Ok(FocusSessionId(self.conn.last_insert_rowid()))
    }

    pub fn update_focus_session(&self, session: &FocusSession) -> Result<(), StoreError> {
        self.conn.execute(
            "
            UPDATE focus_sessions
            SET status_json = ?1, ended_ms = ?2, note = ?3, aligned_ms = ?4, distraction_ms = ?5
            WHERE id = ?6
            ",
            params![
                serde_json::to_string(&session.status)?,
                session.ended_ms,
                session.note,
                session.aligned_ms,
                session.distraction_ms,
                session.id.0,
            ],
        )?;
        Ok(())
    }

    pub fn list_focus_sessions_between(
        &self,
        start_ms: i64,
        end_ms: i64,
    ) -> Result<Vec<FocusSession>, StoreError> {
        let mut stmt = self.conn.prepare(
            "
            SELECT id, goal_id, mode_json, status_json, started_ms, ended_ms,
                   note, aligned_ms, distraction_ms
            FROM focus_sessions
            WHERE started_ms >= ?1 AND started_ms < ?2
            ORDER BY started_ms DESC
            ",
        )?;

        let rows = stmt.query_map(params![start_ms, end_ms], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, i64>(4)?,
                row.get::<_, Option<i64>>(5)?,
                row.get::<_, String>(6)?,
                row.get::<_, i64>(7)?,
                row.get::<_, i64>(8)?,
            ))
        })?;

        let mut sessions = Vec::new();
        for row in rows {
            let (sid, gid, mode_s, status_s, started_ms, ended_ms, note, aligned, distraction) =
                row?;
            let mode: FocusMode = serde_json::from_str(&mode_s)?;
            let status: FocusStatus = serde_json::from_str(&status_s)?;
            sessions.push(FocusSession {
                id: FocusSessionId(sid),
                goal_id: GoalId(gid),
                mode,
                status,
                started_ms,
                ended_ms,
                note,
                aligned_ms: aligned,
                distraction_ms: distraction,
            });
        }
        Ok(sessions)
    }

    pub fn load_running_focus_session(&self) -> Result<Option<FocusSession>, StoreError> {
        let running_json = serde_json::to_string(&FocusStatus::Running)?;
        let row = self
            .conn
            .query_row(
                "
                SELECT id, goal_id, mode_json, status_json, started_ms, ended_ms,
                       note, aligned_ms, distraction_ms
                FROM focus_sessions
                WHERE status_json = ?1
                ORDER BY started_ms DESC
                LIMIT 1
                ",
                params![running_json],
                |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, i64>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, i64>(4)?,
                        row.get::<_, Option<i64>>(5)?,
                        row.get::<_, String>(6)?,
                        row.get::<_, i64>(7)?,
                        row.get::<_, i64>(8)?,
                    ))
                },
            )
            .optional()?;

        let Some((sid, gid, mode_s, status_s, started_ms, ended_ms, note, aligned, distraction)) =
            row
        else {
            return Ok(None);
        };

        let mode: FocusMode = serde_json::from_str(&mode_s)?;
        let status: FocusStatus = serde_json::from_str(&status_s)?;
        Ok(Some(FocusSession {
            id: FocusSessionId(sid),
            goal_id: GoalId(gid),
            mode,
            status,
            started_ms,
            ended_ms,
            note,
            aligned_ms: aligned,
            distraction_ms: distraction,
        }))
    }

    pub fn load_focus_session(
        &self,
        id: FocusSessionId,
    ) -> Result<Option<FocusSession>, StoreError> {
        let row = self
            .conn
            .query_row(
                "
                SELECT id, goal_id, mode_json, status_json, started_ms, ended_ms,
                       note, aligned_ms, distraction_ms
                FROM focus_sessions
                WHERE id = ?1
                ",
                params![id.0],
                |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, i64>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, i64>(4)?,
                        row.get::<_, Option<i64>>(5)?,
                        row.get::<_, String>(6)?,
                        row.get::<_, i64>(7)?,
                        row.get::<_, i64>(8)?,
                    ))
                },
            )
            .optional()?;

        let Some((sid, gid, mode_s, status_s, started_ms, ended_ms, note, aligned, distraction)) =
            row
        else {
            return Ok(None);
        };

        let mode: FocusMode = serde_json::from_str(&mode_s)?;
        let status: FocusStatus = serde_json::from_str(&status_s)?;
        Ok(Some(FocusSession {
            id: FocusSessionId(sid),
            goal_id: GoalId(gid),
            mode,
            status,
            started_ms,
            ended_ms,
            note,
            aligned_ms: aligned,
            distraction_ms: distraction,
        }))
    }

    pub fn interned_count(&self) -> Result<i64, StoreError> {
        let count: i64 =
            self.conn
                .query_row("SELECT COUNT(*) FROM interned_strings", [], |row| {
                    row.get(0)
                })?;
        Ok(count)
    }

    /// Expose helper for future upsert paths that reuse `self.conn`.
    pub fn ensure_interned(&self, value: &str) -> Result<i64, StoreError> {
        self.intern(value)
    }

    pub fn upsert_app_path(&self, exe: &str, exe_path: &str) -> Result<(), StoreError> {
        if exe.is_empty() || exe_path.is_empty() {
            return Ok(());
        }
        self.conn.execute(
            "
            INSERT INTO app_metadata (exe_key, exe_path)
            VALUES (?1, ?2)
            ON CONFLICT(exe_key) DO UPDATE SET exe_path = excluded.exe_path
            ",
            params![exe.to_ascii_lowercase(), exe_path],
        )?;
        Ok(())
    }

    pub fn load_app_paths(&self) -> Result<BTreeMap<String, String>, StoreError> {
        let mut stmt = self
            .conn
            .prepare("SELECT exe_key, exe_path FROM app_metadata")?;
        let rows = stmt.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        let mut map = BTreeMap::new();
        for row in rows {
            let (key, path) = row?;
            map.insert(key, path);
        }
        Ok(map)
    }

    pub fn add_ignored_app(&self, exe: &str) -> Result<(), StoreError> {
        let key = exe.trim().to_ascii_lowercase();
        if key.is_empty() {
            return Ok(());
        }
        self.conn.execute(
            "INSERT OR IGNORE INTO ignored_apps (exe_key) VALUES (?1)",
            params![key],
        )?;
        Ok(())
    }

    pub fn remove_ignored_app(&self, exe: &str) -> Result<(), StoreError> {
        let key = exe.trim().to_ascii_lowercase();
        self.conn
            .execute("DELETE FROM ignored_apps WHERE exe_key = ?1", params![key])?;
        Ok(())
    }

    pub fn load_ignored_apps(&self) -> Result<BTreeSet<String>, StoreError> {
        let mut stmt = self
            .conn
            .prepare("SELECT exe_key FROM ignored_apps ORDER BY exe_key ASC")?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        let mut set = BTreeSet::new();
        for row in rows {
            set.insert(row?);
        }
        Ok(set)
    }

    pub fn upsert_app_alias(&self, exe: &str, alias: &str) -> Result<(), StoreError> {
        let key = exe.trim().to_ascii_lowercase();
        let clean_alias = alias.trim();
        if key.is_empty() || clean_alias.is_empty() {
            return Ok(());
        }
        self.conn.execute(
            "
            INSERT INTO app_aliases (exe_key, alias)
            VALUES (?1, ?2)
            ON CONFLICT(exe_key) DO UPDATE SET alias = excluded.alias
            ",
            params![key, clean_alias],
        )?;
        Ok(())
    }

    pub fn delete_app_alias(&self, exe: &str) -> Result<(), StoreError> {
        let key = exe.trim().to_ascii_lowercase();
        self.conn
            .execute("DELETE FROM app_aliases WHERE exe_key = ?1", params![key])?;
        Ok(())
    }

    pub fn load_app_aliases(&self) -> Result<BTreeMap<String, String>, StoreError> {
        let mut stmt = self
            .conn
            .prepare("SELECT exe_key, alias FROM app_aliases ORDER BY exe_key ASC")?;
        let rows = stmt.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        let mut map = BTreeMap::new();
        for row in rows {
            let (key, alias) = row?;
            map.insert(key, alias);
        }
        Ok(map)
    }

    pub fn set_pref(&self, key: &str, value: &str) -> Result<(), StoreError> {
        self.conn.execute(
            "
            INSERT INTO ui_prefs (key, value)
            VALUES (?1, ?2)
            ON CONFLICT(key) DO UPDATE SET value = excluded.value
            ",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn get_pref(&self, key: &str) -> Result<Option<String>, StoreError> {
        let val = self
            .conn
            .query_row(
                "SELECT value FROM ui_prefs WHERE key = ?1",
                params![key],
                |row| row.get::<_, String>(0),
            )
            .optional()?;
        Ok(val)
    }
}

fn intern_on(conn: &Connection, value: &str) -> Result<i64, StoreError> {
    conn.execute(
        "INSERT OR IGNORE INTO interned_strings (value) VALUES (?1)",
        params![value],
    )?;
    let id: i64 = conn.query_row(
        "SELECT id FROM interned_strings WHERE value = ?1",
        params![value],
        |row| row.get(0),
    )?;
    Ok(id)
}

fn presence_to_str(presence: PresenceState) -> &'static str {
    match presence {
        PresenceState::Active => "active",
        PresenceState::PassiveMedia => "passive_media",
        PresenceState::Idle => "idle",
    }
}

fn parse_presence(value: &str) -> Option<PresenceState> {
    match value {
        "active" => Some(PresenceState::Active),
        "passive_media" => Some(PresenceState::PassiveMedia),
        "idle" => Some(PresenceState::Idle),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stores_interned_spans_and_updates_rollups() {
        let mut store = Store::open_in_memory().expect("open memory store");
        let spans = vec![
            ActivitySpan {
                start_ms: 10 * 3_600_000,
                end_ms: 10 * 3_600_000 + 60_000,
                layer: ActivityLayer::Primary,
                exe: "blender.exe".to_owned(),
                title: "doughnut.blend".to_owned(),
                workspace: Some("3: blender".to_owned()),
                presence: PresenceState::Active,
            },
            ActivitySpan {
                start_ms: 10 * 3_600_000 + 60_000,
                end_ms: 10 * 3_600_000 + 180_000,
                layer: ActivityLayer::Primary,
                exe: "blender.exe".to_owned(),
                title: "doughnut.blend".to_owned(),
                workspace: Some("3: blender".to_owned()),
                presence: PresenceState::Active,
            },
        ];

        store.insert_spans(&spans, 0, 4).expect("insert spans");
        assert_eq!(store.interned_count().expect("count"), 3);

        let loaded = store
            .load_spans_between(0, 24 * 3_600_000)
            .expect("load spans");
        assert_eq!(loaded.len(), 2);

        let rollups = store.load_rollups(0, 1).expect("load rollups");
        assert_eq!(rollups.len(), 1);
        assert_eq!(rollups[0].total_ms, 180_000);
        assert_eq!(rollups[0].exe, "blender.exe");
    }

    #[test]
    fn persists_goals_rules_and_focus_sessions() {
        let store = Store::open_in_memory().expect("open memory store");
        let goal_id = store
            .insert_goal(&Goal {
                id: GoalId(0),
                name: "Blender".to_owned(),
                group: GoalGroup::Build,
                kind: GoalKind::Target,
                target_mins: 60,
                min_streak_mins: Some(20),
                schedule: Schedule::default(),
                control: ControlLevel::Gentle,
                priority: 10,
                archived: false,
            })
            .expect("insert goal");

        let goals = store.list_goals().expect("list goals");
        assert_eq!(goals.len(), 1);
        assert_eq!(goals[0].id, goal_id);

        store
            .insert_rule(&Rule {
                id: RuleId(0),
                goal_id,
                matcher: MatchExpr::ExeEquals {
                    value: "blender.exe".to_owned(),
                },
                attribution: Attribution::Exclusive,
                priority: 5,
            })
            .expect("insert rule");
        assert_eq!(store.list_rules().expect("list rules").len(), 1);

        let session_id = store
            .insert_focus_session(&FocusSession {
                id: FocusSessionId(0),
                goal_id,
                mode: FocusMode::Pomodoro {
                    work_mins: 25,
                    break_mins: 5,
                },
                status: FocusStatus::Completed,
                started_ms: 0,
                ended_ms: Some(25 * 60_000),
                note: "Blocked base mesh".to_owned(),
                aligned_ms: 24 * 60_000,
                distraction_ms: 60_000,
            })
            .expect("insert session");

        let loaded = store
            .load_focus_session(session_id)
            .expect("load session")
            .expect("session exists");
        assert_eq!(loaded.note, "Blocked base mesh");
    }

    #[test]
    fn updates_and_deletes_goals_and_rules_and_seeds_once() {
        let store = Store::open_in_memory().expect("open memory store");
        store.seed_starter_goals().expect("seed once");
        store.seed_starter_goals().expect("seed idempotent");

        let mut goals = store.list_goals().expect("list goals");
        assert_eq!(goals.len(), 3);

        let mut coding = goals.remove(0);
        coding.target_mins = 180;
        store.update_goal(&coding).expect("update goal");
        assert_eq!(
            store.list_goals().expect("list updated")[0].target_mins,
            180
        );

        let rules_before = store.list_rules().expect("list rules");
        assert!(!rules_before.is_empty());
        store.delete_rule(rules_before[0].id).expect("delete rule");
        assert_eq!(
            store.list_rules().expect("after delete").len(),
            rules_before.len() - 1
        );

        store.delete_goal(coding.id).expect("delete goal");
        assert_eq!(store.list_goals().expect("after goal delete").len(), 2);
    }

    #[test]
    fn persists_ignored_apps_aliases_and_prefs() {
        let store = Store::open_in_memory().expect("open memory store");
        store.add_ignored_app("Taskmgr.exe").expect("add ignore");
        assert!(
            store
                .load_ignored_apps()
                .expect("load")
                .contains("taskmgr.exe")
        );

        store
            .remove_ignored_app("taskmgr.exe")
            .expect("remove ignore");
        assert!(store.load_ignored_apps().expect("load empty").is_empty());

        store
            .upsert_app_alias("PathOfExileSteam.exe", "Path of Exile")
            .expect("add alias");
        assert_eq!(
            store
                .load_app_aliases()
                .expect("load aliases")
                .get("pathofexilesteam.exe")
                .map(String::as_str),
            Some("Path of Exile")
        );
        store
            .delete_app_alias("pathofexilesteam.exe")
            .expect("delete alias");
        assert!(store.load_app_aliases().expect("empty aliases").is_empty());

        store.set_pref("hide_window_titles", "1").expect("set pref");
        assert_eq!(
            store
                .get_pref("hide_window_titles")
                .expect("get pref")
                .as_deref(),
            Some("1")
        );
    }
}

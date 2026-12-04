use std::path::Path;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use rusqlite::{Connection, OpenFlags};

use super::{unix_now, GoalRow, SessionRow, SessionWrite, Snapshot, StatsEvent, StatsRequest};

const FILE_NAME: &str = "productivity.db";

const GMT_OFFSET_SQL: &str = "SELECT CAST(strftime('%s','now','localtime') AS INTEGER) - CAST(strftime('%s','now') AS INTEGER)";

const SCHEMA: &str = concat!(
    "CREATE TABLE IF NOT EXISTS db_version(\n[version] INTEGER NOT NULL PRIMARY KEY\n);\n",
    "CREATE TABLE IF NOT EXISTS app_sessions(\n[EndDate] INTEGER DEFAULT NULL, \n[GMTOffset] INTEGER NOT NULL, \n[StartDate] INTEGER NOT NULL, \n[SessionId] INTEGER NOT NULL PRIMARY KEY\n);\n",
    "CREATE TABLE IF NOT EXISTS productivity_sessions(\n[GMTOffset] INTEGER NOT NULL, \n[StartDate] INTEGER NOT NULL, \n[EndDate] INTEGER DEFAULT NULL, \n[WordsDeleted] INTEGER NOT NULL DEFAULT 0, \n[WordsAdded] INTEGER NOT NULL DEFAULT 0, \n[PagesAdded] REAL NOT NULL DEFAULT 0, \n[PagesDeleted] REAL NOT NULL DEFAULT 0, \n[DocumentIndex] INTEGER DEFAULT NULL, \n[SessionId] INTEGER NOT NULL PRIMARY KEY\n);\n",
    "CREATE TABLE IF NOT EXISTS writing_sprints(\n[GMTOffset] INTEGER NOT NULL, \n[StartDate] INTEGER NOT NULL, \n[EndDate] INTEGER DEFAULT NULL, \n[ActualSeconds] INTEGER DEFAULT NULL, \n[SecondsGoals] INTEGER DEFAULT NULL, \n[SessionId] INTEGER NOT NULL PRIMARY KEY\n);\n",
    "CREATE TABLE IF NOT EXISTS productivity_goals(\n[GMTOffset] INTEGER NOT NULL, \n[EndDate] INTEGER DEFAULT NULL, \n[GoalValue] REAL NOT NULL, \n[StartDate] INTEGER NOT NULL, \n[GoalFrequencyId] INTEGER NOT NULL, \n[GoalTypeId] INTEGER NOT NULL, \n[GoalId] INTEGER NOT NULL PRIMARY KEY\n);\n",
    "CREATE TABLE IF NOT EXISTS goal_types(\n[GoalTypeDescription] TEXT NOT NULL, \n[GoalTypeId] INTEGER NOT NULL PRIMARY KEY\n);\n",
    "CREATE TABLE IF NOT EXISTS goal_frequencies(\n[GoalFrequencyDescription] TEXT NOT NULL, \n[GoalFrequencyId] INTEGER NOT NULL PRIMARY KEY\n);\n",
    "CREATE TABLE IF NOT EXISTS documents(\n[DocumentId] TEXT NOT NULL, \n[Path] TEXT DEFAULT NULL\n);\n",
    "INSERT OR IGNORE INTO db_version(version) VALUES (2);\n",
    "INSERT OR IGNORE INTO goal_types(GoalTypeDescription, GoalTypeId) VALUES ('Words', 0), ('Pages', 1), ('Time', 2);\n",
    "INSERT OR IGNORE INTO goal_frequencies(GoalFrequencyDescription, GoalFrequencyId) VALUES ('Daily', 0), ('Weekly', 1), ('Monthly', 2), ('Yearly', 3);\n",
);

pub(crate) struct StatsStore {
    sender: Option<Sender<StatsRequest>>,
    events: Receiver<StatsEvent>,
    done: Receiver<()>,
}

impl StatsStore {
    pub(crate) fn start() -> Self {
        let (request_sender, requests) = mpsc::channel();
        let (event_sender, events) = mpsc::channel();
        let (done_sender, done) = mpsc::channel();
        let path = directories::ProjectDirs::from("com", "ScriptCraft", "ScriptCraft")
            .map(|dirs| dirs.data_dir().join(FILE_NAME));
        let sender = path.and_then(|path| {
            eprintln!("Writing stats path: {}", path.display());
            thread::Builder::new()
                .name("scriptcraft-stats".to_owned())
                .spawn(move || worker(&path, requests, event_sender, done_sender))
                .ok()
                .map(|_handle| request_sender)
        });
        Self {
            sender,
            events,
            done,
        }
    }

    pub(crate) fn send(&mut self, request: StatsRequest) {
        if self
            .sender
            .as_ref()
            .is_some_and(|sender| sender.send(request).is_err())
        {
            self.sender = None;
        }
    }

    pub(crate) fn try_event(&self) -> Option<StatsEvent> {
        self.events.try_recv().ok()
    }

    pub(crate) fn shutdown(&mut self, now: i64) {
        self.send(StatsRequest::Shutdown { now });
        if self.sender.take().is_some() {
            let _ = self.done.recv_timeout(Duration::from_secs(3));
        }
    }
}

struct Worker {
    db: Connection,
    events: Sender<StatsEvent>,
    app_session: i64,
    session: Option<(u64, i64)>,
    sprint: Option<i64>,
    writes: u64,
    sent: Option<(i64, u64, i64)>,
    generation: u64,
}

fn document_index(db: &Connection, document_id: Option<&str>) -> rusqlite::Result<i64> {
    let Some(id) = document_id else { return Ok(0) };
    match db.query_row(
        "SELECT rowid FROM documents WHERE DocumentId = ?1 LIMIT 1",
        rusqlite::params![id],
        |row| row.get(0),
    ) {
        Err(rusqlite::Error::QueryReturnedNoRows) => {
            db.execute(
                "INSERT INTO documents(DocumentId) VALUES (?1)",
                rusqlite::params![id],
            )?;
            Ok(db.last_insert_rowid())
        }
        other => other,
    }
}

fn exists(db: &Connection, sql: &str, params: impl rusqlite::Params) -> rusqlite::Result<bool> {
    db.query_row(&format!("SELECT EXISTS(SELECT 1 {sql})"), params, |row| {
        row.get(0)
    })
}

impl Worker {
    fn import(&mut self, path: &Path) -> Result<usize, String> {
        let error = |error: rusqlite::Error| error.to_string();
        let source =
            Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(error)?;
        let version: Option<i64> = source
            .query_row("SELECT max(version) FROM db_version", [], |row| row.get(0))
            .map_err(|_| "not a version 2 productivity database".to_owned())?;
        if version != Some(2) {
            return Err("not a version 2 productivity database".to_owned());
        }
        let sessions = source
            .prepare("SELECT s.GMTOffset, s.StartDate, s.EndDate, s.WordsDeleted, s.WordsAdded, s.PagesAdded, s.PagesDeleted, d.DocumentId FROM productivity_sessions s LEFT JOIN documents d ON d.rowid = s.DocumentIndex WHERE s.EndDate IS NOT NULL AND (s.WordsAdded != 0 OR s.WordsDeleted != 0 OR s.PagesAdded != 0 OR s.PagesDeleted != 0)")
            .map_err(error)?
            .query_map([], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, i64>(3)?,
                    row.get::<_, i64>(4)?,
                    row.get::<_, f64>(5)?,
                    row.get::<_, f64>(6)?,
                    row.get::<_, Option<String>>(7)?,
                ))
            })
            .map_err(error)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(error)?;
        let sprints = source
            .prepare("SELECT GMTOffset, StartDate, EndDate, ActualSeconds, SecondsGoals FROM writing_sprints")
            .map_err(error)?
            .query_map([], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, Option<i64>>(2)?,
                    row.get::<_, Option<i64>>(3)?,
                    row.get::<_, Option<i64>>(4)?,
                ))
            })
            .map_err(error)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(error)?;
        let app_sessions = source
            .prepare("SELECT GMTOffset, StartDate, EndDate FROM app_sessions")
            .map_err(error)?
            .query_map([], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, Option<i64>>(2)?,
                ))
            })
            .map_err(error)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(error)?;
        let goals = source
            .prepare("SELECT GMTOffset, EndDate, GoalValue, StartDate, GoalFrequencyId, GoalTypeId FROM productivity_goals")
            .map_err(error)?
            .query_map([], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, Option<i64>>(1)?,
                    row.get::<_, f64>(2)?,
                    row.get::<_, i64>(3)?,
                    row.get::<_, i64>(4)?,
                    row.get::<_, i64>(5)?,
                ))
            })
            .map_err(error)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(error)?;
        drop(source);

        let tx = self.db.transaction().map_err(error)?;
        let mut added = 0;
        for (offset, start, end, deleted, words, pages_added, pages_deleted, document) in &sessions
        {
            let found = exists(
                &tx,
                "FROM productivity_sessions WHERE StartDate = ?1 AND EndDate = ?2 AND GMTOffset = ?3 AND WordsAdded = ?4 AND WordsDeleted = ?5 AND PagesAdded = ?6 AND PagesDeleted = ?7",
                rusqlite::params![start, end, offset, words, deleted, pages_added, pages_deleted],
            )
            .map_err(error)?;
            if found {
                continue;
            }
            let index = document_index(&tx, document.as_deref()).map_err(error)?;
            tx.execute(
                "INSERT INTO productivity_sessions(GMTOffset, StartDate, EndDate, WordsDeleted, WordsAdded, PagesAdded, PagesDeleted, DocumentIndex) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                rusqlite::params![offset, start, end, deleted, words, pages_added, pages_deleted, index],
            )
            .map_err(error)?;
            added += 1;
        }
        for (offset, start, end, actual, goal) in &sprints {
            let found = exists(
                &tx,
                "FROM writing_sprints WHERE StartDate = ?1 AND EndDate IS ?2 AND ActualSeconds IS ?3 AND SecondsGoals IS ?4",
                rusqlite::params![start, end, actual, goal],
            )
            .map_err(error)?;
            if !found {
                tx.execute(
                    "INSERT INTO writing_sprints(GMTOffset, StartDate, EndDate, ActualSeconds, SecondsGoals) VALUES (?1, ?2, ?3, ?4, ?5)",
                    rusqlite::params![offset, start, end, actual, goal],
                )
                .map_err(error)?;
            }
        }
        for (offset, start, end) in &app_sessions {
            let found = exists(
                &tx,
                "FROM app_sessions WHERE StartDate = ?1 AND EndDate IS ?2",
                rusqlite::params![start, end],
            )
            .map_err(error)?;
            if !found {
                tx.execute(
                    "INSERT INTO app_sessions(GMTOffset, StartDate, EndDate) VALUES (?1, ?2, ?3)",
                    rusqlite::params![offset, start, end],
                )
                .map_err(error)?;
            }
        }
        for (offset, end, value, start, frequency, goal_type) in &goals {
            let found = exists(
                &tx,
                "FROM productivity_goals WHERE StartDate = ?1 AND GoalTypeId = ?2 AND GoalFrequencyId = ?3 AND GoalValue = ?4 AND EndDate IS ?5",
                rusqlite::params![start, goal_type, frequency, value, end],
            )
            .map_err(error)?;
            if found {
                continue;
            }
            if end.is_none()
                && exists(
                    &tx,
                    "FROM productivity_goals WHERE GoalTypeId = ?1 AND GoalFrequencyId = ?2 AND EndDate IS NULL",
                    rusqlite::params![goal_type, frequency],
                )
                .map_err(error)?
            {
                continue;
            }
            tx.execute(
                "INSERT INTO productivity_goals(GMTOffset, EndDate, GoalValue, StartDate, GoalFrequencyId, GoalTypeId) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                rusqlite::params![offset, end, value, start, frequency, goal_type],
            )
            .map_err(error)?;
        }
        tx.commit().map_err(error)?;
        self.writes += 1;
        Ok(added)
    }

    fn export(&self, path: &Path) -> Result<(), String> {
        let tmp = path.with_extension("db.tmp");
        let _ = std::fs::remove_file(&tmp);
        let result = tmp
            .to_str()
            .ok_or_else(|| "path is not valid UTF-8".to_owned())
            .and_then(|text| {
                self.db
                    .execute("VACUUM INTO ?1", rusqlite::params![text])
                    .map_err(|error| error.to_string())
            })
            .and_then(|_| std::fs::rename(&tmp, path).map_err(|error| error.to_string()));
        if result.is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
        result
    }

    fn write_session(&mut self, write: &SessionWrite) -> rusqlite::Result<()> {
        if let Some((_, id)) = self.session.filter(|(token, _)| *token == write.token) {
            self.db.execute(
                "UPDATE productivity_sessions SET EndDate = ?1, WordsAdded = ?2, WordsDeleted = ?3, PagesAdded = ?4, PagesDeleted = ?5 WHERE SessionId = ?6",
                rusqlite::params![write.end, write.words_added, write.words_deleted, write.pages_added, write.pages_deleted, id],
            )?;
            return Ok(());
        }
        let document = document_index(&self.db, write.document_id.as_deref())?;
        self.db.execute(
            "INSERT INTO productivity_sessions(GMTOffset, StartDate, EndDate, WordsDeleted, WordsAdded, PagesAdded, PagesDeleted, DocumentIndex) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            rusqlite::params![
                gmt_offset(&self.db),
                write.start,
                write.end,
                write.words_deleted,
                write.words_added,
                write.pages_added,
                write.pages_deleted,
                document
            ],
        )?;
        self.session = Some((write.token, self.db.last_insert_rowid()));
        Ok(())
    }

    fn start_sprint(&mut self, start: i64, goal_seconds: Option<i64>) -> rusqlite::Result<()> {
        self.db.execute(
            "INSERT INTO writing_sprints(GMTOffset, StartDate, SecondsGoals) VALUES (?1, ?2, ?3)",
            rusqlite::params![gmt_offset(&self.db), start, goal_seconds],
        )?;
        self.sprint = Some(self.db.last_insert_rowid());
        Ok(())
    }

    fn end_sprint(&mut self, end: i64, actual_seconds: i64) -> rusqlite::Result<()> {
        let Some(id) = self.sprint.take() else {
            return Ok(());
        };
        self.db.execute(
            "UPDATE writing_sprints SET EndDate = ?1, ActualSeconds = ?2 WHERE SessionId = ?3",
            rusqlite::params![end, actual_seconds, id],
        )?;
        Ok(())
    }

    fn set_goal(
        &mut self,
        goal_type: i64,
        frequency: i64,
        value: Option<f64>,
        now: i64,
    ) -> rusqlite::Result<()> {
        let offset = gmt_offset(&self.db);
        let tx = self.db.transaction()?;
        tx.execute(
            "UPDATE productivity_goals SET EndDate = ?1 WHERE GoalTypeId = ?2 AND GoalFrequencyId = ?3 AND EndDate IS NULL",
            rusqlite::params![now, goal_type, frequency],
        )?;
        if let Some(value) = value {
            tx.execute(
                "INSERT INTO productivity_goals(GMTOffset, GoalValue, StartDate, GoalFrequencyId, GoalTypeId) VALUES (?1, ?2, ?3, ?4, ?5)",
                rusqlite::params![offset, value, now, frequency, goal_type],
            )?;
        }
        tx.commit()
    }

    fn snapshot(&mut self) -> rusqlite::Result<()> {
        let data_version: i64 = self
            .db
            .query_row("PRAGMA data_version", [], |row| row.get(0))?;
        let offset = gmt_offset(&self.db);
        let state = (data_version, self.writes, offset);
        if self.sent == Some(state) {
            return Ok(());
        }
        let sessions = self
            .db
            .prepare(
                "SELECT StartDate, EndDate, GMTOffset, WordsAdded, WordsDeleted, PagesAdded, PagesDeleted FROM productivity_sessions WHERE EndDate IS NOT NULL AND EndDate >= StartDate ORDER BY StartDate",
            )?
            .query_map([], |row| {
                Ok(SessionRow {
                    start: row.get(0)?,
                    end: row.get(1)?,
                    gmt_offset: row.get(2)?,
                    words_added: row.get(3)?,
                    words_deleted: row.get(4)?,
                    pages_added: row.get(5)?,
                    pages_deleted: row.get(6)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let goals = self
            .db
            .prepare("SELECT GoalTypeId, GoalFrequencyId, GoalValue FROM productivity_goals WHERE EndDate IS NULL")?
            .query_map([], |row| {
                Ok(GoalRow {
                    goal_type: row.get(0)?,
                    frequency: row.get(1)?,
                    value: row.get(2)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        self.generation += 1;
        let _ = self.events.send(StatsEvent::Snapshot(Arc::new(Snapshot {
            generation: self.generation,
            sessions,
            goals,
            gmt_offset: offset,
        })));
        self.sent = Some(state);
        Ok(())
    }

    fn open(path: &Path, events: Sender<StatsEvent>) -> Result<Self, String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        let db = Connection::open(path).map_err(|error| error.to_string())?;
        db.busy_timeout(Duration::from_secs(2))
            .map_err(|error| error.to_string())?;
        let version: Option<i64> = db
            .query_row("SELECT max(version) FROM db_version", [], |row| row.get(0))
            .unwrap_or(None);
        if let Some(version) = version.filter(|version| *version != 2) {
            return Err(format!("unsupported db_version {version}"));
        }
        db.execute_batch(SCHEMA)
            .map_err(|error| error.to_string())?;
        db.execute(
            "INSERT INTO app_sessions(GMTOffset, StartDate) VALUES (?1, ?2)",
            (gmt_offset(&db), unix_now()),
        )
        .map_err(|error| error.to_string())?;
        let app_session = db.last_insert_rowid();
        Ok(Self {
            db,
            events,
            app_session,
            session: None,
            sprint: None,
            writes: 0,
            sent: None,
            generation: 0,
        })
    }
}

fn worker(
    path: &Path,
    requests: Receiver<StatsRequest>,
    events: Sender<StatsEvent>,
    done: Sender<()>,
) {
    let mut state = match Worker::open(path, events) {
        Ok(worker) => worker,
        Err(error) => {
            eprintln!("Warning: writing stats disabled: {error}");
            return;
        }
    };
    for request in requests {
        match request {
            StatsRequest::Shutdown { now } => {
                report(state.db.execute(
                    "UPDATE app_sessions SET EndDate = ?1 WHERE SessionId = ?2",
                    (now, state.app_session),
                ));
                break;
            }
            StatsRequest::Session(write) => {
                let result = state.write_session(&write);
                state.writes += u64::from(result.is_ok());
                report(result);
            }
            StatsRequest::SprintStart {
                start,
                goal_seconds,
            } => {
                let result = state.start_sprint(start, goal_seconds);
                state.writes += u64::from(result.is_ok());
                report(result);
            }
            StatsRequest::SprintEnd {
                end,
                actual_seconds,
            } => {
                let result = state.end_sprint(end, actual_seconds);
                state.writes += u64::from(result.is_ok());
                report(result);
            }
            StatsRequest::SetGoal {
                goal_type,
                frequency,
                value,
                now,
            } => {
                let result = state.set_goal(goal_type, frequency, value, now);
                state.writes += u64::from(result.is_ok());
                report(result);
            }
            StatsRequest::Snapshot => report(state.snapshot()),
            StatsRequest::Import(path) => {
                let result = state.import(&path);
                let _ = state.events.send(StatsEvent::Imported(result));
            }
            StatsRequest::Export(path) => {
                let result = state.export(&path);
                let _ = state.events.send(StatsEvent::Exported(result));
            }
        }
    }
    let _ = done.send(());
}

fn gmt_offset(db: &Connection) -> i64 {
    db.query_row(GMT_OFFSET_SQL, [], |row| row.get(0))
        .unwrap_or(0)
}

fn report<T>(result: rusqlite::Result<T>) {
    if let Err(error) = result {
        eprintln!("Warning: writing stats: {error}");
    }
}

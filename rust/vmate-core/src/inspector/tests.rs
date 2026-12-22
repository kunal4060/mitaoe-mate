use std::fs;
use std::path::PathBuf;

use super::history::{activity_bytes, activity_save, activity_trim};
use super::*;
use vmate_domain::policy::inspector_runs::{RunTrigger, runs_of};

fn parse(text: &str) -> Vec<LogLine> {
    text.lines()
        .filter_map(|line| LogLine::parse(line.trim()))
        .collect()
}

fn runs(text: &str, since: i64) -> Vec<Run> {
    runs_of(&group_flows(&parse(text)), since)
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "vmate-core-inspector-{name}-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("logs")).unwrap();
    dir
}

// Real lines from the emulator's app.jsonl.
const SAMPLE: &str = r#"
    {"ev":"start","flow":"e6995947","l":"info","msg":"core_init start","src":"flow","step":"core_init","t":1793868775720}
    {"flow":"e6995947","l":"info","ms":0,"msg":"done","outcome":"ok","src":"core.new","t":1793868775727}
    {"ev":"done","flow":"e6995947","l":"info","ms":"10","msg":"core_init done","src":"flow","step":"core_init","t":1793868775728,"outcome":"ok"}
    {"l":"info","msg":"tab timetable","src":"ui.shell","t":1793868776070}
    {"ev":"start","flow":"aa","l":"info","msg":"attendance.refresh start","src":"flow","step":"attendance.refresh","t":1793868777000}
    {"flow":"aa","l":"warn","ms":812,"msg":"done","outcome":"Offline","error":"no route to host","src":"core.fetch_attendance","t":1793868777812,"regno":"23BCE1234"}
    {"ev":"failed","flow":"aa","l":"warn","ms":"815","msg":"attendance.refresh failed: Offline","src":"flow","step":"attendance.refresh","t":1793868777815,"outcome":"Offline"}
    {"ev":"start","flow":"bb","l":"info","msg":"timetable.refresh start","src":"flow","step":"timetable.refresh","t":1793868779000}
"#;

#[test]
fn view_filters_flows_and_lines() {
    let dir = temp_dir("filters");
    fs::write(
        dir.join("logs/app.jsonl"),
        SAMPLE.lines().map(str::trim).collect::<Vec<_>>().join("\n") + "\n",
    )
    .unwrap();
    let view = LogView::open(&dir, 2000);
    assert!(view.poll());
    let ids = |min: LogLevel, text: &str, filter: FlowFilter| {
        let list = view.flows(min, text.into(), filter, 0);
        assert_eq!(list.total, 3);
        list.flows
            .into_iter()
            .map(|flow| flow.id)
            .collect::<Vec<_>>()
    };
    assert_eq!(ids(LogLevel::Warn, "", FlowFilter::Any), ["aa"]);
    assert_eq!(ids(LogLevel::Trace, "No Route", FlowFilter::Any), ["aa"]);
    assert_eq!(ids(LogLevel::Trace, "", FlowFilter::Any).len(), 3);
    assert_eq!(ids(LogLevel::Trace, "", FlowFilter::Running), ["bb"]);
    let detail = |source: LineSource| {
        view.flow("aa".into(), LogLevel::Warn, String::new(), source, 0)
            .unwrap()
            .lines
            .len()
    };
    assert_eq!(
        (detail(LineSource::Both), detail(LineSource::Kotlin)),
        (2, 0)
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn tail_reads_appends_rolls_and_keeps_the_last_n() {
    let dir = temp_dir("tail");
    let log = dir.join("logs/app.jsonl");
    let line = |n: i64| {
        format!(
            r#"{{"t":{n},"l":"info","src":"s","msg":"m{n}","flow":"f{}"}}"#,
            n % 3
        ) + "\n"
    };
    let times = |view: &LogView| view.lines().iter().map(|line| line.t).collect::<Vec<_>>();
    fs::write(
        log.with_extension("jsonl.1"),
        (1..=5).map(line).collect::<String>(),
    )
    .unwrap();
    fs::write(
        &log,
        (6..=8).map(line).collect::<String>() + r#"{"t":9,"l":"in"#,
    )
    .unwrap();
    let view = LogView::open(&dir, 6);
    assert!(view.poll());
    assert_eq!(times(&view), (3..=8).collect::<Vec<_>>());
    assert!(!view.poll());
    // The torn line completes, one more arrives.
    let mut text = fs::read_to_string(&log).unwrap();
    text += &(r#"fo","src":"s","msg":"m9"}"#.to_string() + "\n" + &line(10));
    fs::write(&log, text).unwrap();
    assert!(view.poll());
    assert_eq!(times(&view), (5..=10).collect::<Vec<_>>());
    // Roll-over: app.jsonl -> .1, a new app.jsonl.
    fs::rename(&log, log.with_extension("jsonl.1")).unwrap();
    fs::write(&log, line(11)).unwrap();
    assert!(view.poll());
    assert_eq!(times(&view), (6..=11).collect::<Vec<_>>());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn history_keeps_finished_runs_once_and_trims_the_oldest() {
    let dir = temp_dir("history");
    let flow = |id: &str, t: i64| {
        format!(
            r#"{{"ev":"start","flow":"{id}","msg":"marks.refresh start","src":"flow","step":"marks.refresh","t":{t}}}
{{"flow":"{id}","msg":"response vtop.vitap.ac.in/vtop/doStudentMarkView 200 90ms","src":"rust.network","t":{}}}
{{"flow":"{id}","ms":100,"msg":"done","outcome":"ok","src":"core.fetch_marks","t":{}}}
{{"ev":"done","flow":"{id}","msg":"marks.refresh done","outcome":"ok","src":"flow","step":"marks.refresh","t":{}}}
"#,
            t + 100,
            t + 105,
            t + 110
        )
    };
    let cache = dir.to_string_lossy().into_owned();
    fs::write(
        dir.join("logs/app.jsonl"),
        flow("a", 1000) + &flow("b", 2000),
    )
    .unwrap();
    activity_save(cache.clone(), 0);
    activity_save(cache.clone(), 0);
    let saved = history::load(&dir);
    let ids: Vec<&str> = saved.iter().map(|run| run.id.as_str()).collect();
    assert_eq!(ids, ["b", "a"]);
    assert_eq!(saved[0], runs(&flow("b", 2000), 0)[0]);
    // Older saved runs show after the logs' own; one the logs still hold shows once.
    fs::write(
        dir.join("logs/app.jsonl"),
        flow("b", 2000) + &flow("c", 3000),
    )
    .unwrap();
    let view = LogView::open(&dir, 2000);
    view.poll();
    let shown: Vec<String> = view
        .runs(0, false, true)
        .into_iter()
        .map(|run| run.id)
        .collect();
    assert_eq!(shown, ["c", "b", "a"]);
    // Kotlin's lines read back, and trimming drops whole lines from the front.
    let kotlin = r#"{"id":"k","flows":["k"],"title":"Marks","trigger":"AfterOtp","t":5,"steps":[{"label":"OTP","state":"WaitingOtp","t":5,"pages":[{"name":"Marks","status":"200"}],"count":1}]}"#;
    assert_eq!(
        history::decode(kotlin).map(|run| (run.trigger, run.waiting)),
        Some((RunTrigger::AfterOtp, true))
    );
    activity_trim(cache.clone(), activity_bytes(cache.clone()) - 1);
    let ids: Vec<String> = history::load(&dir).into_iter().map(|run| run.id).collect();
    assert_eq!(ids, ["b"]);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn history_archives_settled_otp_and_survives_a_torn_file() {
    let dir = temp_dir("history-robust");
    let cache = dir.to_string_lossy().into_owned();
    // A run that ended at the OTP prompt in a previous process: settled
    // at save, or it was dropped as "waiting" and never archived.
    fs::write(
        dir.join("logs/app.jsonl"),
        concat!(
            "{\"ev\":\"start\",\"flow\":\"a\",\"msg\":\"marks.refresh start\",\"src\":\"flow\",\"step\":\"marks.refresh\",\"t\":1000}\n",
            "{\"flow\":\"a\",\"ms\":1,\"msg\":\"done\",\"outcome\":\"OtpRequired\",\"src\":\"core.fetch_marks\",\"t\":1001}\n",
            "{\"ev\":\"failed\",\"flow\":\"a\",\"msg\":\"marks.refresh failed\",\"outcome\":\"OtpRequired\",\"src\":\"flow\",\"step\":\"marks.refresh\",\"t\":1002}\n",
        ),
    )
    .unwrap();
    activity_save(cache.clone(), 5000);
    let saved = history::load(&dir);
    assert_eq!(saved.len(), 1);
    assert!(!saved[0].waiting);
    assert_eq!(saved[0].steps.last().unwrap().state, StepState::Skipped);
    assert!(saved[0].steps.last().unwrap().end_t.is_some());

    // Duplicate ids, then a torn append with no newline: the next save
    // must not glue onto the torn line, and load keeps one copy per id.
    let stored = |id: &str, title: &str| {
        format!(
            "{{\"id\":\"{id}\",\"flows\":[\"{id}\"],\"title\":\"{title}\",\"trigger\":\"Opened\",\"t\":2000,\"steps\":[{{\"label\":\"Marks\",\"state\":\"Done\",\"t\":2000,\"end\":2100,\"pages\":[],\"count\":1}}]}}\n"
        )
    };
    let history_path = dir.join("activity.jsonl");
    let mut text = fs::read_to_string(&history_path).unwrap();
    text += &stored("d", "Old");
    text += &stored("d", "New");
    text += "{\"id\":\"x\",\"tit";
    fs::write(&history_path, text).unwrap();
    fs::write(
        dir.join("logs/app.jsonl"),
        concat!(
            "{\"ev\":\"start\",\"flow\":\"b\",\"msg\":\"marks.refresh start\",\"src\":\"flow\",\"step\":\"marks.refresh\",\"t\":3000}\n",
            "{\"flow\":\"b\",\"msg\":\"response vtop.vitap.ac.in/vtop/doStudentMarkView 200 90ms\",\"src\":\"rust.network\",\"t\":3100}\n",
            "{\"flow\":\"b\",\"ms\":100,\"msg\":\"done\",\"outcome\":\"ok\",\"src\":\"core.fetch_marks\",\"t\":3105}\n",
            "{\"ev\":\"done\",\"flow\":\"b\",\"msg\":\"marks.refresh done\",\"outcome\":\"ok\",\"src\":\"flow\",\"step\":\"marks.refresh\",\"t\":3110}\n",
        ),
    )
    .unwrap();
    activity_save(cache.clone(), 5000);
    let loaded = history::load(&dir);
    let ids: Vec<&str> = loaded.iter().map(|run| run.id.as_str()).collect();
    assert_eq!(ids, ["b", "d", "a"]);
    assert_eq!(loaded[1].title, "New");

    // Invalid UTF-8 costs its line, not the file; trim still shrinks it.
    let mut bytes = fs::read(&history_path).unwrap();
    bytes.extend_from_slice(b"\xff\xfe\n");
    fs::write(&history_path, bytes).unwrap();
    assert_eq!(history::load(&dir).len(), 3);
    activity_trim(cache.clone(), 10);
    assert!(activity_bytes(cache) <= 10);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn saved_waiting_and_running_steps_settle_and_blank_cache_reads_nothing() {
    let dir = temp_dir("saved-settle");
    fs::write(
        dir.join("activity.jsonl"),
        concat!(
            "{\"id\":\"k\",\"flows\":[\"k\"],\"title\":\"Marks\",\"trigger\":\"AfterOtp\",\"t\":5,\"steps\":[{\"label\":\"OTP\",\"state\":\"WaitingOtp\",\"t\":5,\"pages\":[],\"count\":1}]}\n",
            "{\"id\":\"r\",\"flows\":[\"r\"],\"title\":\"Marks\",\"trigger\":\"Opened\",\"t\":6,\"steps\":[{\"label\":\"Marks\",\"state\":\"Running\",\"t\":6,\"pages\":[],\"count\":1}]}\n",
        ),
    )
    .unwrap();
    let view = LogView::open(&dir, 2000);
    view.poll();
    let shown = view.runs(5000, false, true);
    assert_eq!(shown.len(), 2);
    assert!(shown.iter().all(|run| !run.waiting && !run.running));
    assert!(
        shown
            .iter()
            .all(|run| run.steps[0].state == StepState::Skipped && run.steps[0].end_t.is_some())
    );
    let _ = fs::remove_dir_all(&dir);

    // No cache dir: never a cwd-relative logs/ or activity.jsonl.
    let blank = LogView::open(Path::new(""), 10);
    assert!(!blank.poll());
    assert!(blank.runs(0, false, true).is_empty());
}

#[test]
fn blank_cache_history_touches_nothing() {
    // A caller before attach passes no cache dir: bytes/trim/save must
    // not read or truncate a cwd-relative activity.jsonl.
    assert_eq!(activity_bytes(String::new()), 0);
    activity_trim(String::new(), 0);
    activity_save(String::new(), 0);
}

#[test]
fn saved_runs_newer_than_the_logs_still_show_first() {
    let dir = temp_dir("runs-order");
    // The log holds an old run; history holds a newer one whose log rolled.
    let flow = |id: &str, t: i64| {
        format!(
            "{{\"ev\":\"start\",\"flow\":\"{id}\",\"msg\":\"marks.refresh start\",\"src\":\"flow\",\"step\":\"marks.refresh\",\"t\":{t}}}\n{{\"flow\":\"{id}\",\"msg\":\"response vtop.vitap.ac.in/vtop/doStudentMarkView 200 90ms\",\"src\":\"rust.network\",\"t\":{}}}\n{{\"flow\":\"{id}\",\"ms\":100,\"msg\":\"done\",\"outcome\":\"ok\",\"src\":\"core.fetch_marks\",\"t\":{}}}\n{{\"ev\":\"done\",\"flow\":\"{id}\",\"msg\":\"marks.refresh done\",\"outcome\":\"ok\",\"src\":\"flow\",\"step\":\"marks.refresh\",\"t\":{}}}\n",
            t + 100,
            t + 105,
            t + 110
        )
    };
    fs::write(dir.join("logs/app.jsonl"), flow("old", 1000)).unwrap();
    fs::write(
        dir.join("activity.jsonl"),
        "{\"id\":\"new\",\"flows\":[\"new\"],\"title\":\"Marks\",\"trigger\":\"Opened\",\"t\":9000,\"steps\":[{\"label\":\"Marks\",\"state\":\"Done\",\"t\":9000,\"end\":9100,\"pages\":[],\"count\":1}]}\n",
    )
    .unwrap();
    let view = LogView::open(&dir, 2000);
    view.poll();
    let shown: Vec<String> = view
        .runs(0, false, true)
        .into_iter()
        .map(|r| r.id)
        .collect();
    assert_eq!(shown, ["new", "old"]);
    let _ = fs::remove_dir_all(&dir);
}

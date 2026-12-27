use super::voice::script;
use super::*;
use ai_providers::Connections;
use contracts::{
    EditorialProfileDto, ExampleService, LanguageDto, LimitDto, MontageService, PlatformDto,
    PostService, ToolboxService,
};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

const CAPTURES: &str = "VIDEO_EDITOR_TEST_CAPTURES";
const PROGRAM: &str = "#!/bin/sh
here=\"$VIDEO_EDITOR_TEST_CAPTURES\"
number=$(ls \"$here\" | grep -c '^request')
printf '%s\\n' \"$@\" > \"$here/outside.$number\"
pwd >> \"$here/outside.$number\"
cat > \"$here/part\"
mv \"$here/part\" \"$here/request.$number\"
cat \"$here/reply.$number\"
";
const CONNECTIONS: [AiConnectionDto; 3] = [
    AiConnectionDto::ClaudeKey,
    AiConnectionDto::ClaudePlan,
    AiConnectionDto::ChatGptPlan,
];
const SHOWN: [&str; 4] = [
    "Hola a todos",
    "talk.mp4",
    "Nota del perfil",
    "Un vídeo de prueba",
];

type Calls = Vec<(&'static str, Value)>;

fn captured(folder: &Path) -> usize {
    let files = std::fs::read_dir(folder).unwrap();
    let names = files.map(|file| file.unwrap().file_name().into_string().unwrap());
    names.filter(|name| name.starts_with("request.")).count()
}

fn answer_api(mut stream: TcpStream, folder: &Path) {
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let mut head = String::new();
    while !head.ends_with("\r\n\r\n") {
        if reader.read_line(&mut head).unwrap() == 0 {
            return;
        }
    }
    let length = head
        .lines()
        .filter_map(|line| line.split_once(':'))
        .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
        .map_or(0, |(_, value)| value.trim().parse().unwrap());
    let mut body = vec![0; length];
    reader.read_exact(&mut body).unwrap();
    let number = captured(folder);
    std::fs::write(folder.join(format!("outside.{number}")), head).unwrap();
    std::fs::write(folder.join(format!("request.{number}")), body).unwrap();
    let reply = std::fs::read(folder.join(format!("reply.{number}"))).unwrap();
    let length = reply.len();
    write!(
        stream,
        "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\nconnection: close\r\ncontent-length: {length}\r\n\r\n"
    )
    .unwrap();
    stream.write_all(&reply).unwrap();
}

fn reply(connection: AiConnectionDto, calls: &Calls) -> String {
    let requested: Vec<_> = calls
        .iter()
        .map(|(name, input)| json!({"name": name, "arguments": input.to_string()}))
        .collect();
    let structured = json!({"message": "", "calls": requested});
    match connection {
        AiConnectionDto::ClaudePlan => json!({
            "is_error": false, "session_id": "s1", "result": "", "structured_output": structured,
        })
        .to_string(),
        AiConnectionDto::ChatGptPlan => [
            json!({"type": "thread.started", "thread_id": "t1"}),
            json!({"type": "item.completed", "item": {
                "type": "agent_message", "text": structured.to_string(),
            }}),
        ]
        .map(|event| event.to_string())
        .join("\n"),
        _ => {
            let content: Vec<_> = calls
                .iter()
                .enumerate()
                .map(|(index, (name, input))| {
                    json!({"type": "tool_use", "id": format!("t{index}"), "name": name, "input": input})
                })
                .collect();
            json!({
                "id": "msg_1", "type": "message", "role": "assistant", "model": "claude",
                "content": content, "stop_reason": "tool_use", "stop_sequence": null,
                "usage": {"input_tokens": 1, "output_tokens": 1},
            })
            .to_string()
        }
    }
}

struct Cloud {
    connection: AiConnectionDto,
    folder: PathBuf,
}

impl Cloud {
    fn will_answer(&self, turns: &[Calls]) {
        for file in std::fs::read_dir(&self.folder).unwrap() {
            std::fs::remove_file(file.unwrap().path()).unwrap();
        }
        for (number, calls) in turns.iter().enumerate() {
            let path = self.folder.join(format!("reply.{number}"));
            std::fs::write(path, reply(self.connection, calls)).unwrap();
        }
    }

    fn requests(&self) -> Vec<(String, String)> {
        let read = |kind: &str, number: usize| {
            std::fs::read_to_string(self.folder.join(format!("{kind}.{number}"))).unwrap()
        };
        (0..captured(&self.folder))
            .map(|number| (read("request", number), read("outside", number)))
            .collect()
    }

    fn message_and_rest(&self, request: &str, notice: &str) -> (String, String) {
        if self.connection != AiConnectionDto::ClaudeKey {
            let fixed = request.strip_suffix(notice);
            let fixed = fixed.unwrap_or_else(|| panic!("the notice is not the end of {request}"));
            return (notice.into(), fixed.into());
        }
        let mut body: Value = serde_json::from_str(request).unwrap();
        let messages = body["messages"].take();
        assert_eq!(messages.as_array().unwrap().len(), 1);
        let content = &messages[0]["content"];
        let text = content.as_str().or_else(|| {
            assert_eq!(content.as_array()?.len(), 1);
            content[0]["text"].as_str()
        });
        (text.unwrap().into(), body.to_string())
    }
}

struct Office {
    core: Core,
    project: Uuid,
    never: Vec<String>,
    cloud: Cloud,
}

impl Office {
    async fn start(&self, request: AiRequestDto) -> Result<JobId, ServiceError> {
        let (core, project) = (&self.core, self.project);
        match request {
            AiRequestDto::Draft { brief } => core.generate_draft(project, brief).await,
            AiRequestDto::Change { request } => core.refine(project, request).await,
            AiRequestDto::ChangeWithin { request, limit } => {
                core.refine_within(project, request, limit).await
            }
            AiRequestDto::Script { brief } => core.write_script(project, brief).await,
            AiRequestDto::Post { platform, language } => {
                core.write_post(project, platform, language).await
            }
        }
    }

    fn keeps_private(&self, sent: &str) {
        for private in &self.never {
            assert!(!sent.contains(private.as_str()), "{private} in {sent}");
        }
        assert!(!sent.contains("base64"));
    }

    async fn asks_first_and_sends_the_notice(&self, request: AiRequestDto, turns: &[Calls]) {
        let connection = self.cloud.connection;
        self.cloud.will_answer(turns);
        self.core.set_cloud_consent(false).await.unwrap();
        assert_eq!(
            self.start(request.clone()).await,
            Err(ServiceError::ConsentRequired),
            "{connection:?}"
        );
        let notice = self.core.preview_outbound(self.project, request.clone());
        let notice = notice.await.unwrap();
        assert_eq!(self.cloud.requests(), [], "{connection:?} before consent");

        self.core.set_cloud_consent(true).await.unwrap();
        let job = self.start(request).await.unwrap();
        let state = finish(&self.core, job).await;
        assert!(matches!(state, JobState::Succeeded { .. }), "{state:?}");
        let sent = self.cloud.requests();
        assert_eq!(sent.len(), turns.len(), "{connection:?}");
        let (message, fixed) = self.cloud.message_and_rest(&sent[0].0, &notice);
        assert_eq!(message, notice, "{connection:?}");
        for shown in SHOWN {
            assert!(!fixed.contains(shown), "{shown} outside the notice");
        }
        for (body, outside) in &sent {
            self.keeps_private(body);
            self.keeps_private(outside);
            for shown in SHOWN {
                assert!(!outside.contains(shown), "{shown} in {outside}");
            }
        }
    }

    async fn only_repeats_the_request_and_the_profile_to_choose_options(&self) {
        let answer = json!({"set": "basic", "extra": [], "reason": "Es corto."});
        self.cloud.will_answer(&[vec![(toolbox::TOOL, answer)]]);
        self.core.suggest_tools(self.project).await.unwrap();
        let sent = self.cloud.requests();
        assert_eq!(sent.len(), 1);
        assert!(sent[0].0.contains("Un vídeo de prueba"));
        assert!(!sent[0].0.contains("Hola a todos") && !sent[0].0.contains("talk.mp4"));
        self.keeps_private(&sent[0].0);
    }

    async fn a_connection_test_has_no_data(&self) {
        self.cloud.will_answer(&[vec![("ready", json!({}))]]);
        self.core.set_cloud_consent(false).await.unwrap();
        let model = AiModelDto {
            connection: self.cloud.connection,
            model: "tested".into(),
        };
        self.core.test_ai(model).await.unwrap();
        let sent = self.cloud.requests();
        assert_eq!(sent.len(), 1);
        for shown in SHOWN {
            assert!(!sent[0].0.contains(shown), "{shown} in a connection test");
        }
        self.keeps_private(&sent[0].0);
    }
}

async fn office(folder: &TempDir, connection: AiConnectionDto) -> Office {
    let unused = Script::new(false, Vec::new());
    let media = Arc::new(FakeMedia);
    let core = Core::new(Ports {
        ai: Arc::new(Connections::new("http://127.0.0.1:1".into())),
        ..ports(folder, unused, None, Arc::new(Written), media)
    });
    let model = AiModelDto {
        connection,
        model: "chosen".into(),
    };
    let chosen = AiSettingsDto {
        drafts: Some(model.clone()),
        changes: Some(model),
        posts: None,
    };
    core.save_ai_settings(chosen).await.unwrap();
    let profile = EditorialProfileDto {
        content_types: Vec::new(),
        audiences: Vec::new(),
        goals: Vec::new(),
        contexts: Vec::new(),
        tones: Vec::new(),
        notes: "Nota del perfil".into(),
    };
    core.save_profile(profile).await.unwrap();
    let example = folder.path().join("Cliente reservado.mp4");
    std::fs::write(&example, b"example").unwrap();
    let job = core.add_example(example.to_string_lossy().into_owned());
    finish(&core, job.await.unwrap()).await;
    let project = core.create("Proyecto reservado".into()).await.unwrap().id;
    let source = folder.path().join("talk.mp4");
    let paths = vec![source.to_string_lossy().into_owned()];
    finish(&core, core.import(project, paths).await.unwrap()).await;
    let asset = core.assets(project).await.unwrap()[0].id;
    finish(&core, core.analyze(project, asset).await.unwrap()).await;
    Office {
        core,
        project,
        never: vec![
            "reservado".into(),
            folder.path().to_string_lossy().into_owned(),
        ],
        cloud: Cloud {
            connection,
            folder: std::env::var_os(CAPTURES).unwrap().into(),
        },
    }
}

fn closing(first: Calls) -> [Calls; 3] {
    [first, vec![done()], vec![done()]]
}

#[test]
fn the_notice_is_what_every_cloud_connection_receives_after_consent() {
    let folder = TempDir::new().unwrap();
    let (programs, captures) = (folder.path().join("bin"), folder.path().join("captures"));
    for path in [&programs, &captures] {
        std::fs::create_dir(path).unwrap();
    }
    for name in ["claude", "codex"] {
        let path = programs.join(name);
        std::fs::write(&path, PROGRAM).unwrap();
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let kept = captures.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            answer_api(stream.unwrap(), &kept);
        }
    });
    let usual = std::env::var("PATH").unwrap();
    let mut command = std::process::Command::new(std::env::current_exe().unwrap());
    let status = command
        .args(["--exact", "outbound::every_cloud_connection", "--ignored"])
        .env("PATH", format!("{}:{usual}", programs.display()))
        .env("ANTHROPIC_BASE_URL", address)
        .env("ANTHROPIC_API_KEY", "fake")
        .env("HOME", folder.path())
        .env("NO_PROXY", "127.0.0.1")
        .env(CAPTURES, &captures)
        .status();
    assert!(status.unwrap().success());
}

#[tokio::test]
#[ignore = "another test starts it with fake programs and a fake server"]
async fn every_cloud_connection() {
    if std::env::var_os(CAPTURES).is_none() {
        return;
    }
    for connection in CONNECTIONS {
        let first = setup(Script::new(false, Vec::new())).await;
        let office = office(&first.folder, connection).await;
        let help = json!({"refs": ["c1"], "color": "help"});
        let request = AiRequestDto::Draft { brief: brief() };
        let turns = closing(vec![clip("c1", 0, 4000), ("adjust_clips", help)]);
        office
            .asks_first_and_sends_the_notice(request, &turns)
            .await;
        office
            .only_repeats_the_request_and_the_profile_to_choose_options()
            .await;

        let zoom = json!({"ref": "c1", "start_percent": 150, "end_percent": 150});
        let request = AiRequestDto::Change {
            request: "acerca la imagen".into(),
        };
        let turns = closing(vec![("set_zoom", zoom.clone())]);
        office
            .asks_first_and_sends_the_notice(request, &turns)
            .await;
        let timeline = office.core.snapshot(office.project).await.unwrap();
        let limit = LimitDto::Clips(vec![clips(&timeline, TrackType::Video)[0].id]);
        let request = AiRequestDto::ChangeWithin {
            request: "acerca la imagen".into(),
            limit,
        };
        office
            .asks_first_and_sends_the_notice(request, &turns)
            .await;

        let request = AiRequestDto::Script { brief: brief() };
        let turns = [vec![script(10)]];
        office
            .asks_first_and_sends_the_notice(request, &turns)
            .await;
        let request = AiRequestDto::Post {
            platform: PlatformDto::TikTok,
            language: LanguageDto::Spanish,
        };
        let post = json!({"title": "Hola", "description": "Mira.", "hashtags": ["reel"]});
        let turns = [vec![("write_post", post)]];
        office
            .asks_first_and_sends_the_notice(request, &turns)
            .await;
        office.a_connection_test_has_no_data().await;
    }
}

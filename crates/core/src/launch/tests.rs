use std::path::Path;

use svalbard_schema::{CatalogRef, ClientInfo, LockedFile, Storage, Tier, Timestamp};

use super::*;

fn fixture_catalog() -> Catalog {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/catalog/dist/catalog-pro.json");
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

/// A lock with the catalog files whose kit path starts with one of `prefixes` present.
fn lock(catalog: &Catalog, prefixes: &[&str]) -> Lock {
    let now = Timestamp::now();
    Lock {
        lock_version: 1,
        kit_id: "launch-test".into(),
        created_at: now,
        updated_at: now,
        catalog: CatalogRef {
            tier: Tier::Pro,
            revision: catalog.revision.clone(),
        },
        storage: Storage {
            capacity_bytes: 1_000_000,
            reserve_bytes: 0,
        },
        profiles: vec![],
        languages: vec!["en".into()],
        selection: vec![],
        files: catalog
            .kit_files()
            .filter(|file| {
                prefixes
                    .iter()
                    .any(|prefix| file.path().starts_with(prefix))
            })
            .map(|file| LockedFile {
                path: file.path(),
                entry: file.entry.id.clone(),
                variant: file.variant.to_owned(),
                size: file.file.size,
                sha256: file.file.sha256.clone(),
                status: FileStatus::Present,
            })
            .collect(),
        client: ClientInfo {
            version: "2026.12.0".into(),
            platforms: vec![],
        },
    }
}

fn host(platform: Platform, ram_gb: u32, vram_gb: Option<u32>, gpu: Gpu) -> HostProfile {
    HostProfile {
        id: "host".into(),
        template: None,
        label: "Host".into(),
        platform,
        ram_gb,
        vram_gb,
        unified_gb: (gpu == Gpu::Apple).then_some(ram_gb),
        gpu,
    }
}

struct Kit {
    root: PathBuf,
    cache: PathBuf,
    catalog: Catalog,
    lock: Lock,
}

impl Kit {
    fn new(prefixes: &[&str]) -> Self {
        let catalog = fixture_catalog();
        let lock = lock(&catalog, prefixes);
        let base = std::env::temp_dir();
        Self {
            root: base.join("kit"),
            cache: base.join("cache"),
            catalog,
            lock,
        }
    }

    fn resolve(
        &self,
        entry: &str,
        runner: Option<&str>,
        host: &HostProfile,
    ) -> Result<Launch, Error> {
        let request = Request {
            entry,
            runner,
            host,
        };
        resolve(&self.root, &self.lock, &self.catalog, &request, &self.cache)
    }

    fn path(&self, relative: &str) -> OsString {
        native(&self.root, relative).into_os_string()
    }
}

/// `{dir}/rest` as the launch data writes it.
fn under(dir: &Path, rest: &str) -> OsString {
    let mut path = dir.as_os_str().to_owned();
    path.push(rest);
    path
}

fn strings(args: &[&str]) -> Vec<OsString> {
    args.iter().map(OsString::from).collect()
}

#[test]
fn expands_placeholders_and_splices_args() {
    let (dir, files, model) = (
        Path::new("/c/run"),
        Path::new("/k/runners"),
        Path::new("/k/m"),
    );
    let vars = Vars {
        dir,
        files,
        model: Some(model),
    };
    assert_eq!(
        expand("--model={model}/x.gguf", &vars),
        "--model=/k/m/x.gguf"
    );
    assert_eq!(expand("{dir}/bin:{files}", &vars), "/c/run/bin:/k/runners");
    assert_eq!(expand("{unknown} {", &vars), "{unknown} {");
    let tool = Vars {
        model: None,
        ..vars
    };
    assert_eq!(expand("{model}", &tool), "{model}");

    let command: Vec<String> = ["{dir}/run", "{args}", "--port", "1"]
        .map(String::from)
        .into();
    let args = strings(&["-m", "a b"]);
    assert_eq!(
        expand_command(&command, &vars, &args, "x").unwrap(),
        strings(&["/c/run/run", "-m", "a b", "--port", "1"])
    );
    assert_eq!(
        expand_command(&command, &vars, &[], "x").unwrap(),
        strings(&["/c/run/run", "--port", "1"])
    );
    assert!(matches!(
        expand_command(&["--x={args}".into()], &vars, &args, "x"),
        Err(Error::ArgsInsideArgument(_))
    ));
    assert!(matches!(
        expand_command(&["{args}".into()], &vars, &[], "x"),
        Err(Error::EmptyCommand(_))
    ));
}

#[test]
fn picks_the_best_fitting_variant_on_the_kit_and_its_first_runner() {
    let kit = Kit::new(&[
        "models/chat/qwen3.8-4b/",
        "runners/macos-arm64/llama-cpp/",
        "runners/macos-arm64/mlx-lm/",
    ]);
    let mac = host(Platform::MacosArm64, 24, None, Gpu::Apple);

    let launch = kit.resolve("qwen3.8-4b", None, &mac).unwrap();
    let dir = native(&kit.cache, "runners/macos-arm64/llama-cpp/b5123");
    let server = under(&dir, "/bin/llama-server");
    assert_eq!(launch.variant.as_deref(), Some("q8-0"));
    assert_eq!(launch.runner, "llama-cpp");
    assert_eq!(launch.dir, dir);
    assert_eq!(
        launch.archives,
        [native(
            &kit.root,
            "runners/macos-arm64/llama-cpp/b5123/llama-b5123-bin-macos-arm64.zip"
        )]
    );
    assert_eq!(launch.setup, [vec![server.clone(), "--version".into()]]);
    assert_eq!(
        launch.command,
        [
            server,
            "-m".into(),
            under(
                &native(&kit.root, "models/chat/qwen3.8-4b/q8-0"),
                "/qwen3.8-4b-q8_0.gguf"
            ),
            "--port".into(),
            "8080".into()
        ]
    );
    assert_eq!(
        launch.env,
        [("LLAMA_ARG_HOST".to_owned(), "127.0.0.1".into())]
    );
    assert_eq!(
        launch.open.as_ref().map(Url::as_str),
        Some("http://127.0.0.1:8080/")
    );

    // Only the smaller variant runs with mlx-lm.
    let launch = kit.resolve("qwen3.8-4b", Some("mlx-lm"), &mac).unwrap();
    assert_eq!(launch.variant.as_deref(), Some("q4-k-m"));
    assert_eq!(
        launch.command[1..3],
        [
            OsString::from("--model"),
            kit.path("models/chat/qwen3.8-4b/q4-k-m")
        ]
    );

    let small = host(Platform::MacosArm64, 6, None, Gpu::Apple);
    let launch = kit.resolve("qwen3.8-4b", None, &small).unwrap();
    assert_eq!(launch.variant.as_deref(), Some("q4-k-m"));

    assert!(matches!(
        kit.resolve("qwen3.8-4b", Some("comfyui"), &mac),
        Err(Error::UnknownRunner { known, .. }) if known == ["llama-cpp", "mlx-lm"]
    ));
    let cpu_only = host(Platform::MacosArm64, 64, None, Gpu::None);
    assert!(matches!(
        kit.resolve("qwen3.8-4b", None, &cpu_only),
        Err(Error::NoFit(_))
    ));
    let linux = host(Platform::LinuxX64, 16, Some(8), Gpu::Nvidia);
    assert!(matches!(
        kit.resolve("qwen3.8-4b", None, &linux),
        Err(Error::NoBuild {
            platform: Platform::LinuxX64,
            ..
        })
    ));
    assert!(matches!(
        kit.resolve("wikipedia-en", None, &mac),
        Err(Error::NotOnKit(_))
    ));
    assert!(matches!(
        kit.resolve("nope", None, &mac),
        Err(Error::UnknownEntry(_))
    ));
}

#[test]
fn a_tool_starts_its_own_build_without_args() {
    let kit = Kit::new(&["tools/linux-x64/ghidra/"]);
    let linux = host(Platform::LinuxX64, 16, None, Gpu::None);
    let launch = kit.resolve("ghidra", None, &linux).unwrap();
    let dir = native(&kit.cache, "runners/linux-x64/ghidra/11.4");
    assert_eq!(launch.variant, None);
    assert_eq!(launch.archives.len(), 2);
    assert_eq!(launch.command, [under(&dir, "/bin/ghidraRun")]);
    assert_eq!(launch.env, [("JAVA_HOME".to_owned(), under(&dir, "/jdk"))]);
    assert_eq!(launch.open, None);

    let mac = host(Platform::MacosArm64, 16, None, Gpu::Apple);
    assert!(matches!(
        kit.resolve("ghidra", None, &mac),
        Err(Error::NoBuild { .. })
    ));
}

#[test]
fn a_build_without_launch_data_does_not_start() {
    let kit = Kit::new(&[
        "models/image/z-image-turbo/",
        "runners/windows-x64/comfyui/",
    ]);
    let rtx = host(Platform::WindowsX64, 32, Some(16), Gpu::Nvidia);
    assert!(matches!(
        kit.resolve("z-image-turbo", None, &rtx),
        Err(Error::NoLaunch {
            platform: Platform::WindowsX64,
            ..
        })
    ));
}

#[test]
fn an_open_url_must_be_http() {
    let mut kit = Kit::new(&["tools/linux-x64/ghidra/"]);
    let Variants::Platform(variants) = &mut kit
        .catalog
        .entries
        .iter_mut()
        .find(|entry| entry.id == "ghidra")
        .unwrap()
        .variants
    else {
        panic!("ghidra is a tool");
    };
    for build in variants
        .iter_mut()
        .flat_map(|variant| &mut variant.platforms)
    {
        build.open = Some("file:///etc/passwd".into());
    }
    let linux = host(Platform::LinuxX64, 16, None, Gpu::None);
    assert!(matches!(
        kit.resolve("ghidra", None, &linux),
        Err(Error::BadOpenUrl { .. })
    ));
}

#[test]
fn waits_until_the_url_answers_the_server_exits_or_time_runs_out() {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = Url::parse(&format!("http://{}/", listener.local_addr().unwrap())).unwrap();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut request = [0; 1024];
        let read = stream.read(&mut request).unwrap();
        stream.write_all(b"HTTP/1.1 503 Loading\r\n\r\n").unwrap();
        String::from_utf8_lossy(&request[..read]).into_owned()
    });
    let long = Duration::from_secs(10);
    assert_eq!(wait_until_answers(&url, long, || true), Ready::Answered);
    assert!(server.join().unwrap().starts_with("GET / HTTP/1.0\r\n"));

    // The listener is gone, so nothing answers there any more.
    assert_eq!(wait_until_answers(&url, long, || false), Ready::Exited);
    assert_eq!(
        wait_until_answers(&url, Duration::ZERO, || true),
        Ready::TimedOut
    );
}

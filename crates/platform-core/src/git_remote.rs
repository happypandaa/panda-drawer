//! A bounded, anonymous HTTPS read of an explicitly supplied GitHub/Gitee remote.
//! This does not clone, create a repository, save credentials, or change doctor state.
//! The temporary working directory and process environment are private to this check.
use crate::{
    environment::ExecutableInfo,
    git_environment::{GitEnvironmentManager, GitToolchain},
    owned_process::{IoPlan, OwnedProcessRegistry, ProcessOptions},
    ApiError,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    path::{Path, PathBuf},
    process::Stdio,
    sync::Arc,
    time::Duration,
};
use time::{format_description::well_known::Rfc3339, OffsetDateTime};
use tokio::{
    io::AsyncReadExt,
    process::Command,
    sync::{watch, OwnedSemaphorePermit, Semaphore},
    time::Instant,
};

#[cfg(unix)]
#[path = "git_remote/unix.rs"]
mod platform;
#[cfg(windows)]
#[path = "git_remote/windows.rs"]
mod platform;

const CHECK_TIMEOUT: Duration = Duration::from_secs(20);
const INSPECT_TIMEOUT: Duration = Duration::from_secs(60);
const OUTPUT_LIMIT: usize = 64 * 1024;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GitRemoteCheckInput {
    pub url: String,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitRemoteHead {
    pub oid: String,
    pub symbolic_ref: Option<String>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitRemoteCheckResult {
    pub url: String,
    pub provider: String,
    pub transport: String,
    pub state: String,
    pub head: Option<GitRemoteHead>,
    pub git: ExecutableInfo,
    pub checked_at: String,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GitSourceInspectInput {
    pub url: String,
}
/// `state` is `app`, `not-app` or `invalid-manifest`.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitSourceInspection {
    pub url: String,
    pub provider: String,
    pub state: String,
    pub app: Option<Value>,
    pub problem: Option<String>,
    pub checked_at: String,
}
#[derive(Clone)]
pub struct GitRemoteChecker {
    available: Arc<Semaphore>,
    processes: OwnedProcessRegistry,
}
impl Default for GitRemoteChecker {
    fn default() -> Self {
        Self::new()
    }
}
impl GitRemoteChecker {
    pub fn new() -> Self {
        Self::with_processes(OwnedProcessRegistry::default())
    }
    pub(crate) fn with_processes(processes: OwnedProcessRegistry) -> Self {
        Self {
            available: Arc::new(Semaphore::new(1)),
            processes,
        }
    }
    pub async fn check(
        &self,
        environment: &GitEnvironmentManager,
        input: GitRemoteCheckInput,
        stop: watch::Receiver<bool>,
    ) -> Result<GitRemoteCheckResult, ApiError> {
        self.check_with_timeout(environment, input, stop, CHECK_TIMEOUT)
            .await
    }
    async fn check_with_timeout(
        &self,
        environment: &GitEnvironmentManager,
        input: GitRemoteCheckInput,
        mut stop: watch::Receiver<bool>,
        timeout: Duration,
    ) -> Result<GitRemoteCheckResult, ApiError> {
        let deadline = Instant::now() + timeout;
        let remote = validate_url(&input.url)?;
        let prepared = self.prepare(environment, &mut stop, deadline).await?;
        let command = command_for(&prepared.toolchain, &remote.url, &prepared.cwd)?;
        let output = execute(
            command,
            &self.processes,
            prepared.scope.clone(),
            &mut stop,
            deadline,
        )
        .await?;
        if output.exit_code == 2 && !output.stdout.is_empty() {
            return Err(invalid_output());
        }
        let head = parse_head(&output.stdout)?;
        checkpoint(&stop, deadline)?;
        Ok(GitRemoteCheckResult {
            url: remote.url,
            provider: remote.provider.into(),
            transport: "public-https".into(),
            state: if head.is_some() {
                "readable"
            } else {
                "readable-no-head"
            }
            .into(),
            head,
            git: prepared.toolchain.git,
            checked_at: checked_at()?,
        })
    }
    /// Reads only the latest commit's tree and its root `panda.json` before an
    /// app is added, so the user learns whether the link is a 小抽屉 app, an
    /// ordinary open-source project, or an app whose declaration needs fixing.
    /// Blob contents other than `panda.json` are not downloaded where the host
    /// supports partial clone; nothing is kept after the check.
    pub async fn inspect_source(
        &self,
        environment: &GitEnvironmentManager,
        input: GitSourceInspectInput,
        stop: watch::Receiver<bool>,
    ) -> Result<GitSourceInspection, ApiError> {
        self.inspect_source_with_timeout(environment, input, stop, INSPECT_TIMEOUT)
            .await
    }
    async fn inspect_source_with_timeout(
        &self,
        environment: &GitEnvironmentManager,
        input: GitSourceInspectInput,
        mut stop: watch::Receiver<bool>,
        timeout: Duration,
    ) -> Result<GitSourceInspection, ApiError> {
        let deadline = Instant::now() + timeout;
        let remote = validate_url(&input.url)?;
        let prepared = self.prepare(environment, &mut stop, deadline).await?;
        self.inspect_prepared(remote, prepared, &mut stop, deadline)
            .await
    }
    async fn inspect_prepared(
        &self,
        remote: Remote,
        prepared: Prepared,
        stop: &mut watch::Receiver<bool>,
        deadline: Instant,
    ) -> Result<GitSourceInspection, ApiError> {
        let template = prepared.cwd.join("empty-template");
        std::fs::create_dir(&template).map_err(|_| temporary_error())?;
        let mut clone = isolated_command(&prepared.toolchain, &prepared.cwd)?;
        clone
            .args([
                "clone",
                "--quiet",
                "--no-checkout",
                "--depth=1",
                "--filter=blob:none",
                "--single-branch",
                "--no-tags",
                "--no-recurse-submodules",
            ])
            .arg(format!("--template={}", template.display()))
            .args(["--", &remote.url, INSPECT_REPOSITORY]);
        let cloned = execute(
            clone,
            &self.processes,
            prepared.scope.clone(),
            stop,
            deadline,
        )
        .await?;
        if cloned.exit_code != 0 {
            return Err(failed());
        }
        let mut tree = repository_command(&prepared)?;
        tree.args(["ls-tree", "-z", "--full-tree", "HEAD", "--", MANIFEST_NAME]);
        let listed = execute(
            tree,
            &self.processes,
            prepared.scope.clone(),
            stop,
            deadline,
        )
        .await?;
        if listed.exit_code != 0 {
            return Err(invalid_output());
        }
        let result = |state: &str,
                      app: Option<Value>,
                      problem: Option<String>|
         -> Result<GitSourceInspection, ApiError> {
            Ok(GitSourceInspection {
                url: remote.url.clone(),
                provider: remote.provider.into(),
                state: state.into(),
                app,
                problem,
                checked_at: checked_at()?,
            })
        };
        let oid = match parse_manifest_entry(&listed.stdout)? {
            ManifestEntry::Missing => return result("not-app", None, None),
            ManifestEntry::NotFile => {
                return result(
                    "invalid-manifest",
                    None,
                    Some(format!("{MANIFEST_NAME}：不是普通文件")),
                )
            }
            ManifestEntry::Blob(oid) => oid,
        };
        let mut blob = repository_command(&prepared)?;
        blob.args(["cat-file", "blob", &oid]);
        let bytes = match execute(
            blob,
            &self.processes,
            prepared.scope.clone(),
            stop,
            deadline,
        )
        .await
        {
            Ok(output) if output.exit_code == 0 => output.stdout,
            Ok(_) => return Err(failed()),
            Err(error) if error.code == "GIT_REMOTE_OUTPUT_LIMIT" => {
                return result(
                    "invalid-manifest",
                    None,
                    Some(format!("{MANIFEST_NAME}：文件超过 64 KiB 读取上限")),
                )
            }
            Err(error) => return Err(error),
        };
        checkpoint(stop, deadline)?;
        match crate::panda_manifest::PandaManifest::parse(&bytes) {
            Ok(manifest) => result("app", Some(manifest_preview(&manifest)), None),
            Err(error) => result("invalid-manifest", None, Some(error.to_string())),
        }
    }
    /// One admission, one private directory and one resolved Git per request.
    async fn prepare(
        &self,
        environment: &GitEnvironmentManager,
        stop: &mut watch::Receiver<bool>,
        deadline: Instant,
    ) -> Result<Prepared, ApiError> {
        let permit = self.available.clone().try_acquire_owned().map_err(|_| {
            ApiError::new(
                "GIT_REMOTE_CHECK_BUSY",
                "已有一个远端检查正在进行，请等待其结束。",
            )
        })?;
        checkpoint(stop, deadline)?;
        let temporary = tempfile::Builder::new()
            .prefix("local-projects-git-remote-check-")
            .tempdir()
            .map_err(|_| temporary_error())?;
        let cwd = temporary
            .path()
            .canonicalize()
            .map_err(|_| temporary_error())?;
        if !platform::valid_cwd(&cwd) {
            return Err(temporary_error());
        }
        let scope = Arc::new(RemoteCheckScope {
            _permit: permit,
            _temporary: temporary,
        });
        // Resolve exactly once. A later settings edit does not switch this request's tool.
        // Managed-resource verification owns blocking filesystem work before
        // any process record exists. The product's owned request must await it;
        // dropping this future on a deadline would abandon its real I/O join.
        let prepared = environment.prepare_resolution().await;
        checkpoint(stop, deadline)?;
        let prepared = prepared.map_err(|_| environment_unavailable())?;
        let resolved = tokio::select! {
            biased;
            _ = stopped(stop) => return Err(cancelled()),
            _ = tokio::time::sleep_until(deadline) => return Err(timed_out()),
            result = environment.resolve_prepared_with_keep_alive(prepared, scope.clone()) => result,
        };
        let toolchain = match resolved {
            Ok(toolchain) => toolchain,
            Err(error) if error.code.starts_with("PROCESS_") => return Err(error),
            Err(_) => {
                checkpoint(stop, deadline)?;
                return Err(environment_unavailable());
            }
        };
        checkpoint(stop, deadline)?;
        if !supported_version(&toolchain.git.version) {
            return Err(ApiError::new(
                "GIT_REMOTE_VERSION_UNSUPPORTED",
                "此远端检查仅验证支持 Git 2.54.0 和 2.56.0；当前工具选择保持不变。",
            ));
        }
        checkpoint(stop, deadline)?;
        Ok(Prepared {
            toolchain,
            cwd,
            scope,
        })
    }
}
struct Prepared {
    toolchain: GitToolchain,
    cwd: PathBuf,
    scope: Arc<RemoteCheckScope>,
}
const INSPECT_REPOSITORY: &str = "repository";
const MANIFEST_NAME: &str = crate::panda_manifest::MANIFEST_FILE;
fn repository_command(prepared: &Prepared) -> Result<Command, ApiError> {
    let mut command = isolated_command(&prepared.toolchain, &prepared.cwd)?;
    command.arg("-C").arg(INSPECT_REPOSITORY);
    Ok(command)
}
fn checked_at() -> Result<String, ApiError> {
    OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .map_err(|_| ApiError::new("GIT_REMOTE_CHECK_FAILED", "无法记录远端检查时间。"))
}
#[derive(Debug, PartialEq)]
enum ManifestEntry {
    Missing,
    NotFile,
    Blob(String),
}
/// `ls-tree -z HEAD -- panda.json` prints at most the root entry:
/// `<mode> SP <type> SP <oid> TAB panda.json NUL`.
fn parse_manifest_entry(bytes: &[u8]) -> Result<ManifestEntry, ApiError> {
    if bytes.is_empty() {
        return Ok(ManifestEntry::Missing);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| invalid_output())?;
    let entry = text.strip_suffix('\0').ok_or_else(invalid_output)?;
    if entry.contains('\0') {
        return Err(invalid_output());
    }
    let (meta, name) = entry.split_once('\t').ok_or_else(invalid_output)?;
    let mut parts = meta.split(' ');
    let (Some(mode), Some(kind), Some(oid), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(invalid_output());
    };
    if name != MANIFEST_NAME
        || ![40, 64].contains(&oid.len())
        || !oid.bytes().all(|byte| byte.is_ascii_hexdigit())
    {
        return Err(invalid_output());
    }
    if kind != "blob" || !["100644", "100755"].contains(&mode) {
        return Ok(ManifestEntry::NotFile);
    }
    Ok(ManifestEntry::Blob(oid.to_ascii_lowercase()))
}
/// What the add dialog shows before downloading. Secret defaults never leave.
fn manifest_preview(manifest: &crate::panda_manifest::PandaManifest) -> Value {
    let settings: Vec<Value> = manifest
        .configuration
        .as_ref()
        .map(|config| {
            config
                .fields
                .iter()
                .map(|field| {
                    json!({
                        "name": field.name,
                        "label": field.label,
                        "required": field.required,
                        "secret": field.secret,
                        "hasDefault": field.default.is_some(),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    json!({
        "app": manifest.app,
        "localization": manifest.localization,
        "hasBackend": manifest.has_backend(),
        "agent": manifest.agent.is_some(),
        "settings": settings,
    })
}
struct Remote {
    url: String,
    provider: &'static str,
}
fn invalid_url() -> ApiError {
    ApiError::new(
        "GIT_REMOTE_URL_INVALID",
        "请输入标准 GitHub 或 Gitee 的 HTTPS 仓库地址，不包含凭据、端口、查询或额外路径。",
    )
}
/// Browser address of a recorded GitHub/Gitee repository, or nothing for any other value.
pub(crate) fn repository_page(value: &str) -> Option<String> {
    let remote = validate_url(value).ok()?;
    Some(remote.url.trim_end_matches(".git").to_owned())
}
/// The original repository an adapted app still names in its own Git settings.
/// Only the address is read: no Git command, history, or credentials.
pub(crate) fn recorded_repository(root: &Path, remotes: &[&str]) -> Option<String> {
    const CONFIG_LIMIT: u64 = 64 * 1024;
    let git = root.join(".git");
    if !std::fs::symlink_metadata(&git).ok()?.is_dir() {
        return None;
    }
    let config = git.join("config");
    let metadata = std::fs::symlink_metadata(&config).ok()?;
    if !metadata.is_file() || metadata.len() > CONFIG_LIMIT {
        return None;
    }
    let text = std::fs::read_to_string(&config).ok()?;
    remotes.iter().find_map(|name| {
        let url = remote_url(&text, name)?;
        validate_url(&url).ok().map(|remote| remote.url)
    })
}
fn remote_url(config: &str, name: &str) -> Option<String> {
    let header = format!("[remote \"{name}\"]");
    let mut inside = false;
    for line in config.lines().map(str::trim) {
        if line.starts_with('[') {
            inside = line == header;
        } else if inside {
            if let Some((key, value)) = line.split_once('=') {
                if key.trim().eq_ignore_ascii_case("url") {
                    return Some(value.trim().to_owned());
                }
            }
        }
    }
    None
}
fn validate_url(value: &str) -> Result<Remote, ApiError> {
    // Validate the original spelling, before a URL parser could normalize away an
    // explicit :443, escaped separator, dot segment, whitespace, or credentials.
    let (host, provider, path) = if let Some(path) = value.strip_prefix("https://github.com/") {
        ("github.com", "github", path)
    } else if let Some(path) = value.strip_prefix("https://gitee.com/") {
        ("gitee.com", "gitee", path)
    } else {
        return Err(invalid_url());
    };
    if value.len() > 1024 {
        return Err(invalid_url());
    }
    let path = path.strip_suffix('/').unwrap_or(path);
    let mut parts = path.split('/');
    let owner = parts.next().ok_or_else(invalid_url)?;
    let repo = parts.next().ok_or_else(invalid_url)?;
    if parts.next().is_some() || !safe_segment(owner) || !safe_segment(repo) {
        return Err(invalid_url());
    }
    let repo = repo.strip_suffix(".git").unwrap_or(repo);
    if !safe_segment(repo) {
        return Err(invalid_url());
    }
    Ok(Remote {
        url: format!("https://{host}/{owner}/{repo}.git"),
        provider,
    })
}
fn safe_segment(value: &str) -> bool {
    (1..=255).contains(&value.len())
        && value.as_bytes()[0].is_ascii_alphanumeric()
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte))
}
fn supported_version(version: &str) -> bool {
    platform::supported_version(version)
}
fn cancelled() -> ApiError {
    ApiError::new(
        "GIT_REMOTE_CHECK_CANCELLED",
        "服务正在停止，远端检查已取消。",
    )
}
fn timed_out() -> ApiError {
    ApiError::new(
        "GIT_REMOTE_CHECK_TIMEOUT",
        "远端检查超过 20 秒限制，请稍后重试。",
    )
}
fn temporary_error() -> ApiError {
    ApiError::new("GIT_REMOTE_CHECK_FAILED", "无法创建隔离的远端检查目录。")
}
fn environment_unavailable() -> ApiError {
    ApiError::new(
        "GIT_REMOTE_ENVIRONMENT_UNAVAILABLE",
        "Git 工具不可用，请先检查 Git 环境设置。",
    )
}
fn failed() -> ApiError {
    ApiError::new(
        "GIT_REMOTE_CHECK_FAILED",
        "公开 HTTPS 访问未成功；请检查仓库地址、公开访问权限和网络连接。",
    )
}
fn invalid_output() -> ApiError {
    ApiError::new(
        "GIT_REMOTE_OUTPUT_INVALID",
        "远端检查没有返回可识别的 HEAD 信息。",
    )
}
fn checkpoint(stop: &watch::Receiver<bool>, deadline: Instant) -> Result<(), ApiError> {
    if *stop.borrow() || stop.has_changed().is_err() {
        Err(cancelled())
    } else if Instant::now() >= deadline {
        Err(timed_out())
    } else {
        Ok(())
    }
}
async fn stopped(stop: &mut watch::Receiver<bool>) {
    loop {
        if *stop.borrow() {
            return;
        }
        if stop.changed().await.is_err() {
            return;
        }
    }
}
fn isolated_command(toolchain: &GitToolchain, cwd: &Path) -> Result<Command, ApiError> {
    platform::command(toolchain, cwd)
}
fn command_for(toolchain: &GitToolchain, url: &str, cwd: &Path) -> Result<Command, ApiError> {
    let mut command = isolated_command(toolchain, cwd)?;
    command.args(["ls-remote", "--symref", "--exit-code", "--", url, "HEAD"]);
    Ok(command)
}
// The registry owns the real directory and remote-check admission through every
// child and reader join, including the earlier executable-resolution probe.
struct RemoteCheckScope {
    _permit: OwnedSemaphorePermit,
    _temporary: tempfile::TempDir,
}
struct Output {
    stdout: Vec<u8>,
    exit_code: i32,
}
async fn read_output(
    mut stream: impl tokio::io::AsyncRead + Unpin,
    keep: bool,
) -> Result<Vec<u8>, ApiError> {
    let mut output = Vec::new();
    let mut total = 0usize;
    let mut chunk = [0u8; 4096];
    loop {
        let count = stream.read(&mut chunk).await.map_err(|_| failed())?;
        if count == 0 {
            return Ok(output);
        }
        total += count;
        if total > OUTPUT_LIMIT {
            return Err(ApiError::new(
                "GIT_REMOTE_OUTPUT_LIMIT",
                "远端检查输出超过允许大小。",
            ));
        }
        if keep {
            output.extend_from_slice(&chunk[..count]);
        }
    }
}
async fn execute<G: Send + 'static>(
    command: Command,
    processes: &OwnedProcessRegistry,
    keep_alive: G,
    stop: &mut watch::Receiver<bool>,
    deadline: Instant,
) -> Result<Output, ApiError> {
    checkpoint(stop, deadline)?;
    let mut run = processes.start(
        crate::owned_process::OwnedCommand::cleared(command),
        ProcessOptions::new(
            "git-remote",
            deadline.saturating_duration_since(Instant::now()),
        ),
        keep_alive,
        |pipes| {
            drop(pipes.stdin);
            IoPlan::new(read_output(pipes.stdout, true)).drain("stderr", async move {
                read_output(pipes.stderr, false).await.map(|_| ())
            })
        },
    )?;
    let interrupted = tokio::select! {
        biased;
        _ = stopped(stop) => cancelled(),
        _ = tokio::time::sleep_until(deadline) => timed_out(),
        output = &mut run => return remote_output(output),
    };
    run.cancel();
    // A cancellation acknowledgement is not resource closure. Pending cleanup
    // keeps the real scope in the registry and must remain visible to callers.
    match run.await {
        Err(error) if error.code != "PROCESS_CANCELLED" && error.code != "PROCESS_WORK_TIMEOUT" => {
            Err(error)
        }
        _ => Err(interrupted),
    }
}
fn remote_output(
    output: Result<crate::owned_process::ProcessOutput<Vec<u8>>, ApiError>,
) -> Result<Output, ApiError> {
    let output = output.map_err(|error| match error.code.as_str() {
        "PROCESS_CANCELLED" => cancelled(),
        "PROCESS_WORK_TIMEOUT" => timed_out(),
        "PROCESS_SPAWN_FAILED" => failed(),
        _ => error,
    })?;
    let exit_code = output
        .status
        .code()
        .filter(|code| *code == 0 || *code == 2)
        .ok_or_else(failed)?;
    Ok(Output {
        stdout: output.value,
        exit_code,
    })
}
fn valid_symbolic_ref(value: &str) -> bool {
    value.starts_with("refs/")
        && value.len() <= 4096
        && !value.ends_with('.')
        && !value.contains("..")
        && !value.contains("@{")
        && !value
            .chars()
            .any(|ch| ch.is_control() || ch.is_whitespace() || "~^:?*[\\".contains(ch))
        && value
            .split('/')
            .all(|part| !part.is_empty() && !part.starts_with('.') && !part.ends_with(".lock"))
}
fn parse_head(bytes: &[u8]) -> Result<Option<GitRemoteHead>, ApiError> {
    let text = std::str::from_utf8(bytes).map_err(|_| invalid_output())?;
    let mut oid = None;
    let mut symbolic_ref = None;
    for line in text.split_terminator('\n') {
        let (value, reference) = line.split_once('\t').ok_or_else(invalid_output)?;
        if reference.chars().any(char::is_control) || reference.is_empty() {
            return Err(invalid_output());
        }
        // The HEAD pattern also matches tails such as refs/heads/HEAD.
        if reference != "HEAD" {
            continue;
        }
        if let Some(target) = value.strip_prefix("ref: ") {
            if symbolic_ref.is_some() || !valid_symbolic_ref(target) {
                return Err(invalid_output());
            }
            symbolic_ref = Some(target.to_owned());
        } else {
            if oid.is_some()
                || ![40, 64].contains(&value.len())
                || !value.bytes().all(|byte| byte.is_ascii_hexdigit())
                || value.bytes().all(|byte| byte == b'0')
            {
                return Err(invalid_output());
            }
            oid = Some(value.to_ascii_lowercase());
        }
    }
    Ok(oid.map(|oid| GitRemoteHead { oid, symbolic_ref }))
}

#[cfg(test)]
#[path = "git_remote_tests.rs"]
mod tests;

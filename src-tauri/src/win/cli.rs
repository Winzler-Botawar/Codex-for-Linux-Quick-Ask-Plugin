use std::{
    env, fs,
    mem::size_of_val,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    path::{Path, PathBuf},
    process::{Child, Command},
    ptr::null,
};
use windows_sys::Win32::System::JobObjects::*;

pub fn candidates() -> Vec<PathBuf> {
    let mut dirs = env::split_paths(&env::var_os("PATH").unwrap_or_default()).collect::<Vec<_>>();
    // The Store/desktop client may add its versioned bin folder only to
    // processes it launches. Explorer and the login task don't inherit it.
    if let Some(local) = env::var_os("LOCALAPPDATA").map(PathBuf::from) {
        let base = local.join("OpenAI/Codex/bin");
        dirs.push(base.clone());
        let mut versions = fs::read_dir(base)
            .into_iter()
            .flatten()
            .flatten()
            .collect::<Vec<_>>();
        versions.sort_by_key(|e| std::cmp::Reverse(e.metadata().and_then(|v| v.modified()).ok()));
        dirs.extend(versions.into_iter().map(|e| e.path()));
        dirs.push(local.join("Programs/Codex/resources"));
    }
    for (var, suffix) in [
        ("APPDATA", "npm"),
        ("USERPROFILE", ".local/bin"),
        ("USERPROFILE", ".cargo/bin"),
        ("ProgramFiles", "nodejs"),
        ("NVM_SYMLINK", ""),
    ] {
        if let Some(base) = env::var_os(var) {
            dirs.push(PathBuf::from(base).join(suffix));
        }
    }
    let mut paths = Vec::new();
    for dir in dirs.into_iter().filter(|p| p.is_absolute()) {
        for file in [
            "codex.exe",
            "codex.cmd",
            "node_modules/@openai/codex/bin/codex.js",
        ] {
            let path = dir.join(file);
            if path.is_file() && !paths.contains(&path) {
                paths.push(path);
            }
        }
    }
    paths
}

pub fn command(bin: &Path) -> Result<Command, String> {
    if bin.extension().is_some_and(|s| s == "js") {
        let node = bin
            .ancestors()
            .nth(5)
            .map(|p| p.join("node.exe"))
            .filter(|p| p.is_file())
            .or_else(|| {
                env::split_paths(&env::var_os("PATH").unwrap_or_default())
                    .filter(|p| p.is_absolute())
                    .map(|p| p.join("node.exe"))
                    .find(|p| p.is_file())
            })
            .ok_or("找不到 Codex 所需的 Node.js")?;
        let mut cmd = Command::new(node);
        cmd.arg(bin);
        return Ok(cmd);
    }
    // No prompt or selection is ever passed as a command-line argument.
    Ok(Command::new(bin))
}

pub struct Job(OwnedHandle);
impl Job {
    pub fn attach(child: &mut Child) -> Result<Self, String> {
        let job = unsafe {
            let handle = CreateJobObjectW(null(), null());
            if handle.is_null() {
                None
            } else {
                let job = Self(OwnedHandle::from_raw_handle(handle));
                let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
                info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                (SetInformationJobObject(
                    handle,
                    JobObjectExtendedLimitInformation,
                    (&info as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                    size_of_val(&info) as u32,
                ) != 0
                    && AssignProcessToJobObject(handle, child.as_raw_handle()) != 0)
                    .then_some(job)
            }
        };
        job.ok_or_else(|| {
            let _ = child.kill();
            let _ = child.wait();
            "无法为 Codex 创建 Windows 作业对象".into()
        })
    }
    pub fn stop(&self) {
        unsafe {
            TerminateJobObject(self.0.as_raw_handle(), 1);
        }
    }
}

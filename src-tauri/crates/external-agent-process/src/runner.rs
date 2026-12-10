//! 共享进程与行流底座。
//!
//! 各家适配器只写「怎么拼参数」和「怎么把一行映射成事件」，起进程、读行、杀进程树
//! 都在这里，不许各写一套。
//!
//! # 进程树
//!
//! Windows 用 Job Object + `KILL_ON_JOB_CLOSE`：关掉作业句柄，整棵树一起死。
//! Unix 用 `setpgid` 让子进程自成一组，杀的时候打 `-pid`。
//!
//! 这一层不是为了「优雅退出」，是为了取消时连孙进程一起收掉——`.cmd` 垫片下
//! 杀 `cmd.exe` 会把还在跑的孙进程留下。
//!
//! Windows 上「起进程再按 pid 塞进作业」有一段窗口：进程已经在跑，`cmd /C`
//! 可能已经派生出孙进程，而作业只收得住这一刻之后的成员，取消时那些先跑出来的
//! 后代就杀不掉。所以这里改成挂起创建（`CREATE_SUSPENDED`），用创建时的进程句柄
//! 入作业，再恢复主线程——进程在入作业之前一句代码都没执行过。

use std::collections::VecDeque;
use std::process::Stdio;
use std::sync::{Arc, Mutex};

use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio_util::sync::CancellationToken;

use external_agent_core::ExternalAgentError;

#[cfg(windows)]
use windows_sys::Win32::System::Threading::{CREATE_NO_WINDOW, CREATE_SUSPENDED};

/// 起一个外部智能体进程需要的东西。
#[derive(Debug, Clone)]
pub struct ProcessSpec {
    pub program: String,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    pub cwd: String,
}

/// 把配置里写的程序名解析成系统真的能执行的东西：一个完整的程序路径。
///
/// Windows 的 `Command` 走 `CreateProcessW`，它不按 `PATHEXT` 展开裸名。npm 全局装的
/// 外部智能体在 PATH 里同时躺着 `opencode`（sh 脚本）、`opencode.cmd`、`opencode.ps1`：
/// 裸名会被命中成那个 sh 脚本，然后以「不是有效的 Win32 应用」失败，错误只指向程序名，
/// 看不出是解析这一步的问题。所以裸名要自己按 PATH + PATHEXT 找一遍。
///
/// 这里只管找到路径，不管「批处理要不要经 cmd」：`std::process::Command` 在 Windows 上
/// 自己会认 `.cmd` / `.bat`，换成 `cmd.exe /e:ON /v:OFF /d /c "…"` 去跑，参数引号、
/// `%` 展开的规避、尾部反斜杠全由它那套已经跑了很多年的实现负责（std 的
/// `sys::args::windows::make_bat_command_line`）。在调用方再拼一次命令串只会和它分叉：
/// 两套转义各自出错，而且出错都不报错。
///
/// `exists` 注入进来是为了能纯逻辑测解析顺序，不必真去造可执行文件。
///
/// # 相对路径契约
///
/// 带分隔符的相对路径原样返回，最终由系统按**调用进程（PAI 自己）的当前目录**补全，
/// 与 `ProcessSpec::cwd` 无关。依据是 `CreateProcessW` 文档里 `lpApplicationName` 那段：
/// 相对名按「current drive and current directory」补全，而 `lpCurrentDirectory`（也就是
/// 我们传进去的 `current_dir`）只决定子进程的工作目录。
///
/// 所以配置里写相对程序路径，基准是 PAI 启动时所在的目录；要让程序路径跟着会话目录走，
/// 只能写绝对路径。改造前后都是这个行为，这里写出来是为了不让下一个人以为
/// `spec.cwd` 也参与了程序名解析。
fn resolve_program(
    program: &str,
    path_var: &str,
    pathext: &str,
    exists: &dyn Fn(&str) -> bool,
) -> String {
    // 非 Windows 原样交给系统；带分隔符的按路径用；剩下的按 PATH + PATHEXT 找。
    if !cfg!(windows) || program.contains('\\') || program.contains('/') {
        return program.to_string();
    }
    for dir in path_var.split(';').map(str::trim).filter(|dir| !dir.is_empty()) {
        for ext in pathext.split(';').map(str::trim).filter(|ext| !ext.is_empty()) {
            let attempt = format!("{dir}\\{program}{ext}");
            if exists(&attempt) {
                return attempt;
            }
        }
    }
    // 一个带扩展名的都没找到：交给系统按原名执行，报错里带的才是配置里写的那串。
    program.to_string()
}

/// 按当前环境的 PATH / PATHEXT 解析程序名。
///
/// 公开给各协议族 crate：copilot 适配器要在 spawn 之前拿到 shim 的真实路径才能反推包里的
/// 原生 exe。PATH 解析只能有一份，否则两处对「`copilot` 到底落在哪」的判断迟早走岔。
pub fn resolve_program_from_env(program: &str) -> String {
    let path_var = std::env::var("PATH").unwrap_or_default();
    let pathext = std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".to_string());
    resolve_program(program, &path_var, &pathext, &|candidate| {
        std::path::Path::new(candidate).is_file()
    })
}

/// 一次执行怎么结束的。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProcessOutcome {
    /// 进程正常退出。
    Exited,
    /// 被取消，进程树已杀。
    Cancelled,
    /// 起不来或异常退出。
    Failed(String),
}

/// 一个正在运行的外部智能体进程。
pub struct RunningProcess {
    child: Child,
    stdin: Option<ChildStdin>,
    stdout: BufReader<ChildStdout>,
    /// stderr 的最后若干行。
    ///
    /// stderr 必须是 `piped`：外部智能体启动期的失败（垫片坏了、node 版本不对、命令不存在、
    /// 权限被拒）只写在 stderr 里，退回 `null` 时收尾只剩「进程退出码 3」这种没有
    /// 信息量的话，查不出是哪一步没起来。
    ///
    /// 但 `piped` 就必须一直有人读：管道缓冲区（Windows 约 4KB）写满后子进程会阻塞在
    /// `write` 上，整轮永远不返回，且只有 stderr 输出多时才复现。所以 spawn 之后立刻
    /// 起一个后台任务读到 EOF，把尾部留在环形缓冲里。
    stderr_tail: Arc<Mutex<StderrTail>>,
    /// 读 stderr 的后台任务句柄。
    ///
    /// 进程退出后管道 EOF，任务自己收口；`wait` 时再等它一下，好让最后几行先落进缓冲，
    /// 否则「退出码」与「原因」会错位——退出码先到，原因还在管道里没读出来。
    stderr_task: Option<tokio::task::JoinHandle<()>>,
    #[cfg(windows)]
    job: Option<job::Job>,
    #[cfg(unix)]
    pid: u32,
    killed: bool,
}

/// stderr 尾部保留的行数：够放一段启动失败的堆栈，又不会把内存吃满。
const STDERR_TAIL_LINES: usize = 200;

/// stderr 的环形缓冲。
#[derive(Default)]
struct StderrTail {
    lines: VecDeque<String>,
}

impl StderrTail {
    fn push(&mut self, line: String) {
        if self.lines.len() == STDERR_TAIL_LINES {
            self.lines.pop_front();
        }
        self.lines.push_back(line);
    }
}

impl RunningProcess {
    /// 起进程。stdin 留给调用方写第一条消息，stdout 按行读。
    pub fn spawn(spec: &ProcessSpec) -> Result<Self, ExternalAgentError> {
        // 只把程序名解析成完整路径就交给 Command：`.cmd` / `.bat` 由 std 自己换成
        // `cmd.exe /e:ON /v:OFF /d /c "…"` 来跑，参数转义也归它。
        let program = resolve_program_from_env(&spec.program);
        let mut cmd = Command::new(&program);
        cmd.args(&spec.args)
            .current_dir(&spec.cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            // piped 而不是 null：启动失败的原因只在 stderr 里。有人读才不会写满阻塞，
            // 见 `RunningProcess::stderr_tail` 的注释。
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        for (key, value) in &spec.env {
            cmd.env(key, value);
        }
        #[cfg(windows)]
        {
            // 不弹控制台窗口；同时挂起创建，等入作业之后再恢复主线程。
            cmd.creation_flags(CREATE_NO_WINDOW | CREATE_SUSPENDED);
        }
        #[cfg(unix)]
        {
            // 自成进程组，取消时才能用 -pid 一次打掉整组。
            //
            // setpgid 失败就让 spawn 失败：组没建起来的进程，取消时 kill(-pid) 打的是
            // 别的组（pid 被复用）或调用方自己这一组（pid 为 0），比起不来更难查。
            unsafe {
                cmd.pre_exec(|| {
                    if libc::setpgid(0, 0) != 0 {
                        return Err(std::io::Error::last_os_error());
                    }
                    Ok(())
                });
            }
        }

        let mut child = cmd.spawn().map_err(|err| {
            ExternalAgentError::new(format!(
                "启动 {} 失败（实际执行 {program}）: {err}",
                spec.program
            ))
        })?;
        let pid = child.id().unwrap_or(0);
        let stdin = child.stdin.take();
        let stdout = child.stdout.take().ok_or_else(|| {
            ExternalAgentError::new(format!("{} 的 stdout 不可用", spec.program))
        })?;
        // stderr 必须立刻开始读：管道写满会卡死子进程，这一步不能留到 wait 里再做。
        let stderr = child.stderr.take().ok_or_else(|| {
            ExternalAgentError::new(format!("{} 的 stderr 不可用", spec.program))
        })?;
        let stderr_tail = Arc::new(Mutex::new(StderrTail::default()));
        let task_tail = stderr_tail.clone();
        let stderr_task = tokio::spawn(async move {
            let mut reader = BufReader::new(stderr);
            let mut line = String::new();
            loop {
                line.clear();
                match reader.read_line(&mut line).await {
                    // EOF 与读错误都收口：进程已经没了，再读也没有意义。
                    Ok(0) | Err(_) => break,
                    Ok(_) => {
                        if let Ok(mut tail) = task_tail.lock() {
                            tail.push(line.trim_end().to_string());
                        }
                    }
                }
            }
        });

        #[cfg(windows)]
        let job: Option<job::Job> = {
            // 作业建不起来就拒绝启动：进程此刻还挂起着，先杀干净再报错。
            // 这里刻意不做「降级成只杀根进程」——降级路径看着还能用，取消时
            // 却会留下收不掉的孙进程，比启动失败更难查。
            let job = match job::Job::create() {
                Some(job) => job,
                None => {
                    let _ = child.start_kill();
                    return Err(ExternalAgentError::new(format!(
                        "启动 {} 失败：创建进程作业失败，已拒绝启动以免留下无法回收的子进程",
                        spec.program
                    )));
                }
            };
            // 用创建时的进程句柄，不按 pid 重新 OpenProcess：权限随创建者，且进程
            // 还挂起着，句柄不可能已经失效。
            let assigned = match child.raw_handle() {
                Some(handle) => job.assign_process_handle(handle),
                None => false,
            };
            if !assigned {
                let _ = child.start_kill();
                return Err(ExternalAgentError::new(format!(
                    "启动 {} 失败：进程 pid={pid} 无法纳入作业，已拒绝启动以免留下无法回收的子进程",
                    spec.program
                )));
            }
            // 入作业成功才允许跑：这一刻之后派生的孙进程自动继承作业。
            if let Err(err) = job::resume_primary_thread(pid) {
                let _ = child.start_kill();
                return Err(ExternalAgentError::new(format!(
                    "启动 {} 失败：{err}",
                    spec.program
                )));
            }
            Some(job)
        };

        Ok(Self {
            child,
            stdin,
            stdout: BufReader::new(stdout),
            stderr_tail,
            stderr_task: Some(stderr_task),
            #[cfg(windows)]
            job,
            #[cfg(unix)]
            pid,
            killed: false,
        })
    }

    /// 往 stdin 写一段。stdin 已关时返回错误。
    pub async fn write_stdin(&mut self, data: &[u8]) -> std::io::Result<()> {
        use tokio::io::AsyncWriteExt;
        match self.stdin.as_mut() {
            Some(stdin) => {
                stdin.write_all(data).await?;
                stdin.flush().await
            }
            None => Err(std::io::Error::new(
                std::io::ErrorKind::BrokenPipe,
                "stdin 已关闭",
            )),
        }
    }

    /// 关掉 stdin（很多外部智能体靠 stdin EOF 判断输入结束）。
    pub fn close_stdin(&mut self) {
        self.stdin.take();
    }

    /// 读一行。EOF 返回 `Ok(None)`。
    pub async fn read_line(&mut self) -> std::io::Result<Option<String>> {
        let mut buf = String::new();
        let read = self.stdout.read_line(&mut buf).await?;
        if read == 0 {
            Ok(None)
        } else {
            Ok(Some(buf))
        }
    }

    /// 杀掉整棵进程树。重复调用安全。
    pub fn kill_tree(&mut self) {
        if self.killed {
            return;
        }
        self.killed = true;
        #[cfg(windows)]
        {
            // 关掉作业句柄，KILL_ON_JOB_CLOSE 让整棵树一起死。
            self.job.take();
        }
        #[cfg(unix)]
        {
            // 只打自己这一组：pid 为 0 时 `-0` 指的就是调用方所在的进程组，等于自杀。
            // 组建没建起来已经在 spawn 时由 setpgid 的返回值确认过，这里不再兜第二层。
            if self.pid != 0 {
                unsafe {
                    libc::kill(-(self.pid as i32), libc::SIGKILL);
                }
            }
        }
        let _ = self.child.start_kill();
    }

    /// 等进程退出。
    ///
    /// 失败时把 stderr 最后几行拼进原因：退出码只说「怎么死的」，stderr 才说「为什么」。
    pub async fn wait(&mut self) -> ProcessOutcome {
        if self.killed {
            return ProcessOutcome::Cancelled;
        }
        let outcome = match self.child.wait().await {
            Ok(status) if status.success() => ProcessOutcome::Exited,
            Ok(status) => ProcessOutcome::Failed(format!("进程退出码 {:?}", status.code())),
            Err(err) => ProcessOutcome::Failed(format!("等待进程失败: {err}")),
        };
        // 进程退出后管道只会走到 EOF，等读 stderr 的任务收口，最后几行才不会漏。
        // 加超时是因为理论上仍可能被拖住（对端把 stderr 交给了子进程），不能为了诊断
        // 信息把整轮卡在这里。
        if let Some(task) = self.stderr_task.take() {
            let _ = tokio::time::timeout(std::time::Duration::from_millis(200), task).await;
        }
        match outcome {
            ProcessOutcome::Failed(reason) => ProcessOutcome::Failed(self.with_stderr(reason)),
            other => other,
        }
    }

    /// 把 stderr 的最后几行拼到失败原因后面；没抓到输出就原样返回。
    fn with_stderr(&self, reason: String) -> String {
        let tail = match self.stderr_tail.lock() {
            Ok(tail) => tail.lines.iter().cloned().collect::<Vec<_>>(),
            Err(_) => Vec::new(),
        };
        format_failure(&reason, &tail)
    }
}

/// stderr 尾部能带进失败原因的总字节上限。
///
/// 行数上限挡不住「把整段 JSON 打成一行」的外部智能体：200 行照样能塞满会话正文与日志。
/// 超了从头部截断，并把省略的行数写出来。
const STDERR_TAIL_BYTES: usize = 8 * 1024;

/// 把失败原因与 stderr 尾部拼成一段可读文本。
///
/// 先按 [`STDERR_TAIL_BYTES`] 从头部截断，再拼；单行就超上限时截断那一行，
/// 保证至少留一条线索——整段丢掉等于回到「只看到退出码」。
fn format_failure(reason: &str, lines: &[String]) -> String {
    if lines.is_empty() {
        return reason.to_string();
    }
    let mut kept: Vec<String> = Vec::new();
    let mut used = 0usize;
    for line in lines.iter().rev() {
        let size = line.len() + 1;
        if used + size > STDERR_TAIL_BYTES {
            if kept.is_empty() {
                // 最后一行自己就超上限：截断它，别让这一段变成空白。
                let mut cut = STDERR_TAIL_BYTES.saturating_sub(1).min(line.len());
                while cut > 0 && !line.is_char_boundary(cut) {
                    cut -= 1;
                }
                kept.push(format!("{}…（已截断）", &line[..cut]));
            }
            break;
        }
        used += size;
        kept.push(line.clone());
    }
    kept.reverse();
    let omitted = lines.len() - kept.len();
    let mut text = reason.to_string();
    if omitted == 0 {
        text.push_str(&format!("\nstderr 最后 {} 行:", kept.len()));
    } else {
        text.push_str(&format!(
            "\nstderr 最后 {} 行（更早的 {omitted} 行已省略）:",
            kept.len()
        ));
    }
    for line in kept {
        text.push('\n');
        text.push_str(&line);
    }
    text
}

impl Drop for RunningProcess {
    fn drop(&mut self) {
        // 结构体丢弃时把整棵树带走，避免调用方忘了 kill。
        self.kill_tree();
    }
}

/// 读行直到 EOF，把每一行交给 `on_line`；`cancel` 触发时杀树并返回 `Cancelled`。
///
/// 这是适配器最常用的形状：写一条消息，然后把对面吐的每一行翻译成事件。
pub async fn drive_lines<F>(
    process: &mut RunningProcess,
    cancel: &CancellationToken,
    mut on_line: F,
) -> ProcessOutcome
where
    F: FnMut(&str),
{
    loop {
        tokio::select! {
            biased;
            _ = cancel.cancelled() => {
                process.kill_tree();
                return ProcessOutcome::Cancelled;
            }
            line = process.read_line() => {
                match line {
                    Ok(Some(text)) => on_line(&text),
                    Ok(None) => break,
                    Err(err) => {
                        process.kill_tree();
                        return ProcessOutcome::Failed(format!("读 stdout 失败: {err}"));
                    }
                }
            }
        }
    }
    process.wait().await
}

#[cfg(windows)]
pub mod job {
    use std::mem::zeroed;
    use std::ptr::{null, null_mut};

    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Thread32First, Thread32Next, TH32CS_SNAPTHREAD, THREADENTRY32,
    };
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectBasicAccountingInformation,
        JobObjectExtendedLimitInformation, QueryInformationJobObject, SetInformationJobObject,
        TerminateJobObject, JOBOBJECT_BASIC_ACCOUNTING_INFORMATION,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };
    use windows_sys::Win32::System::Threading::{
        OpenProcess, OpenThread, ResumeThread, PROCESS_SET_QUOTA, PROCESS_TERMINATE,
        THREAD_SUSPEND_RESUME,
    };

    /// 一个挂着子进程的作业对象。丢弃时关句柄，`KILL_ON_JOB_CLOSE` 触发整树死亡。
    pub struct Job(HANDLE);

    impl Job {
        /// 建作业并配好 `KILL_ON_JOB_CLOSE`：句柄一关，作业里的进程全部死。
        ///
        /// 失败返回 `None`，这里不替调用方决定要不要降级。
        pub fn create() -> Option<Self> {
            unsafe {
                let job = CreateJobObjectW(null(), null());
                if job.is_null() {
                    return None;
                }
                let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = zeroed();
                info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                let configured = SetInformationJobObject(
                    job,
                    JobObjectExtendedLimitInformation,
                    &info as *const _ as *const _,
                    std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                );
                if configured == 0 {
                    CloseHandle(job);
                    return None;
                }
                Some(Job(job))
            }
        }

        /// 把进程纳入作业。
        ///
        /// 传进来的是挂起创建时拿到的那个进程句柄：句柄现成、权限随创建者，不必再
        /// `OpenProcess` 一次。必须在进程仍挂起时调用——那一刻它一句代码都没跑过，
        /// 一个后代也不存在，作业因此能收住整棵树。
        pub fn assign_process_handle(&self, process: HANDLE) -> bool {
            if process.is_null() {
                return false;
            }
            unsafe { AssignProcessToJobObject(self.0, process) != 0 }
        }

        /// 按 pid 打开进程再纳入作业。
        ///
        /// 这条路只留给「进程已经跑起来了、句柄不在手上」的调用方（`--version` 探测）。
        /// 它天然带着竞态：从创建到 attach 之间已经派生出去的孙进程收不进作业，取消失不
        /// 掉。`RunningProcess` 不用它——那边是挂起创建 + `assign_process_handle`。
        pub fn attach(pid: u32) -> Option<Self> {
            if pid == 0 {
                return None;
            }
            let job = Self::create()?;
            unsafe {
                let process = OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, 0, pid);
                if process.is_null() {
                    return None;
                }
                let assigned = AssignProcessToJobObject(job.0, process);
                CloseHandle(process);
                if assigned == 0 {
                    return None;
                }
            }
            Some(job)
        }
    }

    impl Drop for Job {
        fn drop(&mut self) {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }

    impl Job {
        /// 立刻终止作业里的全部进程。
        ///
        /// 与 `Drop` 的区别：`Drop` 只是关句柄、靠 `KILL_ON_JOB_CLOSE` 收尾；这里要的是
        /// 「现在就停」，并且停完还能继续查作业里的进程数——所以句柄不能提前丢掉。
        pub fn terminate(&self) {
            unsafe {
                TerminateJobObject(self.0, 1);
            }
        }

        /// 作业里此刻仍活着的进程数。
        ///
        /// 用来验证「杀干净了没有」：超时之后这个数必须归零，否则说明孙进程成了孤儿。
        /// 查询失败返回 `None` —— 「查不出来」与「0 个」必须分开：把查询失败折成 0 会让
        /// 真实泄漏永远看起来是干净的。
        pub fn active_processes(&self) -> Option<u32> {
            unsafe {
                let mut info: JOBOBJECT_BASIC_ACCOUNTING_INFORMATION = zeroed();
                let queried = QueryInformationJobObject(
                    self.0,
                    JobObjectBasicAccountingInformation,
                    &mut info as *mut _ as *mut _,
                    std::mem::size_of::<JOBOBJECT_BASIC_ACCOUNTING_INFORMATION>() as u32,
                    null_mut(),
                );
                if queried == 0 {
                    None
                } else {
                    Some(info.ActiveProcesses)
                }
            }
        }
    }

    // 作业句柄是进程级的，跨线程传递安全；同一时刻只有一个持有者在用。
    unsafe impl Send for Job {}

    /// 唤醒挂起创建出来的进程主线程。
    ///
    /// `CreateProcessW` 只挂起主线程，所以「找 pid 的第一个线程」就是主线程：进程还没
    /// 跑过一句代码，不会自己再开出线程来。找不到就报错——调用方据此杀进程并拒绝启动，
    /// 因为一个永远挂着不动的进程既不会输出也不会退出。
    pub fn resume_primary_thread(pid: u32) -> Result<(), String> {
        if pid == 0 {
            return Err("进程 pid 不可用，无法恢复其主线程".to_string());
        }
        let thread_id = find_first_thread_of_process(pid)
            .ok_or_else(|| format!("找不到 pid={pid} 的线程，无法恢复其主线程"))?;
        let thread = unsafe { OpenThread(THREAD_SUSPEND_RESUME, 0, thread_id) };
        if thread.is_null() {
            return Err(format!("打开 pid={pid} tid={thread_id} 的线程失败"));
        }
        let previous = unsafe { ResumeThread(thread) };
        unsafe {
            CloseHandle(thread);
        }
        // ResumeThread 失败返回 u32::MAX，此时挂起计数没被减掉，进程仍然停着。
        if previous == u32::MAX {
            return Err(format!("恢复 pid={pid} tid={thread_id} 的主线程失败"));
        }
        Ok(())
    }

    /// 取属于 `pid` 的第一个线程 id。快照失败当作「找不到」。
    fn find_first_thread_of_process(pid: u32) -> Option<u32> {
        unsafe {
            let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
            if snapshot == INVALID_HANDLE_VALUE || snapshot.is_null() {
                return None;
            }
            let mut entry: THREADENTRY32 = zeroed();
            entry.dwSize = std::mem::size_of::<THREADENTRY32>() as u32;
            let mut found = None;
            if Thread32First(snapshot, &mut entry) != 0 {
                loop {
                    if entry.th32OwnerProcessID == pid {
                        found = Some(entry.th32ThreadID);
                        break;
                    }
                    if Thread32Next(snapshot, &mut entry) == 0 {
                        break;
                    }
                }
            }
            CloseHandle(snapshot);
            found
        }
    }
}

#[cfg(test)]
mod launch_tests {
    use super::*;

    #[cfg(windows)]
    fn exists_in<'a>(files: &'a [&'a str]) -> impl Fn(&str) -> bool + 'a {
        move |candidate: &str| files.iter().any(|file| *file == candidate)
    }

    /// npm 全局装的程序在 PATH 里同时躺着无扩展名垫片和 `.cmd`。
    ///
    /// 裸名被命中成那个无扩展名文件时，系统只会回一句「不是有效的 Win32 应用」，
    /// 看不出是解析错了。这里钉住：跳过垫片，拿到 `.cmd` 的完整路径。
    ///
    /// 注意断言的是「批处理本身的路径」而不是 `cmd.exe`：`.cmd` 换成 `cmd.exe /c …` 是
    /// `std::process::Command` 自己做的事，这里一旦又返回 `cmd.exe` 加一个手拼的 `/C`，
    /// 就等于绕开 std 那套转义自己再拼一遍——那正是这条要防的退化。
    #[cfg(windows)]
    #[test]
    fn resolve_program_skips_the_extensionless_shim() {
        let files = exists_in(&[r"C:\npm\opencode", r"C:\npm\opencode.CMD"]);
        let program = resolve_program("opencode", r"C:\npm", ".COM;.EXE;.BAT;.CMD", &files);
        assert_eq!(program, r"C:\npm\opencode.CMD");
    }

    /// 有真正的 exe 时优先用 exe：PATHEXT 的顺序就是优先级。
    #[cfg(windows)]
    #[test]
    fn resolve_program_prefers_exe_over_cmd() {
        let files = exists_in(&[r"C:\npm\opencode.CMD", r"C:\npm\opencode.EXE"]);
        let program = resolve_program("opencode", r"C:\npm", ".COM;.EXE;.BAT;.CMD", &files);
        assert_eq!(program, r"C:\npm\opencode.EXE");
    }

    /// 一个都找不到时保留原名：启动失败的报错里带的才是配置里写的那串。
    #[cfg(windows)]
    #[test]
    fn resolve_program_keeps_unknown_program_name() {
        let files = exists_in(&[]);
        let program = resolve_program("opencode", r"C:\npm", ".EXE;.CMD", &files);
        assert_eq!(program, "opencode");
    }

    /// 配置里直接写了路径，就不该再去 PATH 里搜同名文件。
    #[cfg(windows)]
    #[test]
    fn resolve_program_honours_explicit_path() {
        let files = exists_in(&[r"D:\tools\qoder.cmd"]);
        let program = resolve_program(r"D:\tools\qoder.cmd", r"C:\npm", ".EXE;.CMD", &files);
        assert_eq!(program, r"D:\tools\qoder.cmd");
    }

    /// 非 Windows 平台原样交给系统，不猜。
    #[cfg(not(windows))]
    #[test]
    fn resolve_program_passes_through_on_unix() {
        let files = |_: &str| false;
        let program = resolve_program("opencode", "/usr/bin", "", &files);
        assert_eq!(program, "opencode");
    }
}

#[cfg(test)]
mod stderr_tail_tests {
    use super::*;

    /// 环形缓冲只留最后 [`STDERR_TAIL_LINES`] 行，最早的被挤掉。
    #[test]
    fn stderr_tail_keeps_only_the_last_lines() {
        let mut tail = StderrTail::default();
        let extra = 25;
        for index in 0..(STDERR_TAIL_LINES + extra) {
            tail.push(format!("第 {index} 行"));
        }
        assert_eq!(
            tail.lines.len(),
            STDERR_TAIL_LINES,
            "超过上限时必须淘汰最早的行，否则缓冲会无限涨"
        );
        assert_eq!(tail.lines.front().cloned(), Some(format!("第 {extra} 行")));
        assert_eq!(
            tail.lines.back().cloned(),
            Some(format!("第 {} 行", STDERR_TAIL_LINES + extra - 1))
        );
    }

    /// 失败原因里既有退出码又有尾行——这段会进会话与日志，格式必须稳。
    #[test]
    fn failure_reason_carries_exit_code_and_stderr_tail() {
        let lines = vec![
            "Error: Cannot find module 'x'".to_string(),
            "    at run (x.js:1:1)".to_string(),
        ];
        assert_eq!(
            format_failure("进程退出码 Some(3)", &lines),
            "进程退出码 Some(3)\nstderr 最后 2 行:\nError: Cannot find module 'x'\n    at run (x.js:1:1)"
        );
    }

    /// 没抓到 stderr 时只留退出码，不拼一个空标题。
    #[test]
    fn failure_reason_without_stderr_is_the_reason_alone() {
        assert_eq!(format_failure("进程退出码 Some(3)", &[]), "进程退出码 Some(3)");
    }

    /// 行数没超也要按字节截：把整段 JSON 打成一行照样能超过上限。
    #[test]
    fn failure_reason_truncates_by_bytes() {
        // 每行 100 字节，150 行 ≈ 15KB，越过 8KB 上限。
        let lines: Vec<String> = (0..150).map(|index| format!("{index:0>98}AB")).collect();
        let text = format_failure("起不来", &lines);
        assert!(
            text.len() <= STDERR_TAIL_BYTES + 64,
            "拼出来的长度必须落在上限附近，实际 {}",
            text.len()
        );
        assert!(text.contains("已省略"), "截断时要写清省略了多少行: {text}");
    }

    /// 单行就超上限时截断那一行，而不是整段丢掉。
    #[test]
    fn a_single_huge_line_is_truncated_not_dropped() {
        let lines = vec!["x".repeat(STDERR_TAIL_BYTES * 2)];
        let text = format_failure("起不来", &lines);
        assert!(text.contains("…（已截断）"), "至少留一条线索: {text}");
        assert!(text.len() <= STDERR_TAIL_BYTES + 64);
    }

    /// 子进程往 stderr 写超过管道缓冲区的内容也不会卡死。
    ///
    /// 这条是「读任务必须存在」的守卫：`piped` 但没人读时，子进程写满管道缓冲
    /// （Windows 约 4KB、Linux 约 64KB）就阻塞在 write 上、永远不退出。变异方式是把
    /// spawn 里那个读任务换成一个只持有 `stderr`、不读的任务，这条会因超时变红。
    #[tokio::test]
    async fn a_child_flooding_stderr_does_not_block() {
        let spec = noisy_stderr_spec();
        let mut process = RunningProcess::spawn(&spec).expect("起子进程");
        let outcome = tokio::time::timeout(std::time::Duration::from_secs(10), process.wait())
            .await
            .expect("stderr 写满管道后子进程应当照常退出——卡住说明没人读 stderr");
        assert_eq!(outcome, ProcessOutcome::Exited);
        let lines = process
            .stderr_tail
            .lock()
            .expect("stderr 缓冲锁不该中毒")
            .lines
            .len();
        assert!(
            lines > 0,
            "读任务必须真的把内容收下来，只把管道挂着不算"
        );
    }

    /// 往 stderr 打约 200KB 的命令：跨过 Windows 的 4KB 与 Linux 的 64KB 管道缓冲。
    fn noisy_stderr_spec() -> ProcessSpec {
        #[cfg(windows)]
        let (program, args) = (
            "cmd",
            vec![
                "/C".to_string(),
                "for /L %i in (1,1,5000) do @echo 0123456789012345678901234567890123456789 1>&2"
                    .to_string(),
            ],
        );
        #[cfg(not(windows))]
        let (program, args) = (
            "sh",
            vec![
                "-c".to_string(),
                "yes 0123456789012345678901234567890123456789 | head -n 5000 >&2".to_string(),
            ],
        );
        ProcessSpec {
            program: program.to_string(),
            args,
            env: Vec::new(),
            cwd: ".".to_string(),
        }
    }
}

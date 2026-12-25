//! Integration tests for the single-instance protocol.
//!
//! Every Unix test uses its own temporary directory and every Windows test
//! its own pipe name, so stale sockets and in-flight hand-offs never collide
//! with other tests or with a running app.

#![allow(clippy::unwrap_used)]

use std::{
    io::{Read as _, Write as _},
    path::{Path, PathBuf},
    sync::{
        Arc, Barrier, Condvar, Mutex,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

use app_core::single_instance::{Acquire, ServerHandle, SingleInstance};
use serde_json::Value;

#[cfg(unix)]
use std::os::unix::net::{UnixListener, UnixStream};

const WAIT: Duration = Duration::from_secs(5);

/// Isolated endpoint for one test: a short temp-dir socket on Unix, a unique
/// pipe name on Windows.
struct Endpoint {
    #[cfg(unix)]
    _dir: ShortDir,
    path: PathBuf,
}

impl Endpoint {
    fn new(tag: &str) -> Self {
        #[cfg(unix)]
        {
            let dir = ShortDir::new(tag);
            let path = dir.path().join("instance.sock");
            Self { _dir: dir, path }
        }
        #[cfg(windows)]
        {
            static COUNTER: AtomicU64 = AtomicU64::new(0);
            let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = PathBuf::from(format!(
                r"\\.\pipe\gpui-foundry-it-{tag}-{}-{seq}",
                std::process::id()
            ));
            Self { path }
        }
        #[cfg(not(any(unix, windows)))]
        {
            let _ = tag;
            Self {
                path: PathBuf::new(),
            }
        }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

/// Temporary directory with a short path, so the socket fits `SUN_LEN`.
#[cfg(unix)]
struct ShortDir {
    path: PathBuf,
}

#[cfg(unix)]
impl ShortDir {
    fn new(tag: &str) -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = PathBuf::from("/tmp").join(format!("g13-{tag}-{}-{seq}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

#[cfg(unix)]
impl Drop for ShortDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn start_primary(path: &Path, args: &[String]) -> (ServerHandle, mpsc::Receiver<Vec<String>>) {
    let server = match SingleInstance::acquire(path, args).unwrap() {
        Acquire::Primary(server) => server,
        Acquire::Forwarded => panic!("expected the first launch to become primary"),
    };
    let (messages, received) = mpsc::channel();
    let handle = server
        .start(move |message| {
            messages.send(message).unwrap();
        })
        .unwrap();
    (handle, received)
}

fn forward(path: &Path, args: &[String]) -> Acquire {
    SingleInstance::acquire(path, args).unwrap()
}

/// Sends one raw payload on a bare connection and reads the single-line reply.
///
/// The payload is written in chunks and write errors are ignored: the server
/// stops reading at the byte cap and closes the connection, so the tail of an
/// oversized request can fail with a broken pipe while the error reply is
/// still readable.
#[cfg(unix)]
fn raw_request(path: &Path, line: &[u8]) -> Value {
    let mut stream = UnixStream::connect(path).unwrap();
    stream.set_read_timeout(Some(WAIT)).unwrap();
    stream.set_write_timeout(Some(WAIT)).unwrap();
    for chunk in line.chunks(4096) {
        if stream.write_all(chunk).is_err() {
            break;
        }
    }
    let mut reply = String::new();
    stream.read_to_string(&mut reply).unwrap();
    serde_json::from_str(reply.trim()).unwrap()
}

/// Sends one raw payload on a bare pipe connection and polls for the reply
/// with a bounded deadline (Windows streams have no I/O timeout).
///
/// Like the Unix helper, write errors are ignored so an oversized request
/// whose tail is cut off still gets its error reply read.
#[cfg(windows)]
fn raw_request(path: &Path, line: &[u8]) -> Value {
    use interprocess::{
        ConnectWaitMode,
        os::windows::named_pipe::{DuplexPipeStream, pipe_mode},
    };

    let stream = DuplexPipeStream::<pipe_mode::Bytes>::connect_by_path_with_wait_mode(
        path,
        ConnectWaitMode::Timeout(WAIT),
    )
    .unwrap();
    let mut writer = &stream;
    for chunk in line.chunks(4096) {
        if writer.write_all(chunk).is_err() {
            break;
        }
    }
    let _ = writer.flush();
    stream.set_nonblocking(true).unwrap();

    let deadline = Instant::now() + WAIT;
    let mut reader = &stream;
    let mut reply = Vec::new();
    let mut chunk = [0u8; 256];
    while !reply.ends_with(b"\n") {
        match reader.read(&mut chunk) {
            Ok(0) => {
                assert!(Instant::now() < deadline, "timed out waiting for a reply");
                thread::sleep(Duration::from_millis(5));
            }
            Ok(count) => reply.extend_from_slice(&chunk[..count]),
            Err(error)
                if error.kind() == std::io::ErrorKind::WouldBlock
                    || error.raw_os_error() == Some(232) =>
            {
                assert!(Instant::now() < deadline, "timed out waiting for a reply");
                thread::sleep(Duration::from_millis(5));
            }
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(error) => panic!("read failed: {error}"),
        }
    }
    serde_json::from_slice(&reply).unwrap()
}

/// Opens a connection that sends nothing and waits for the primary to cut it
/// off, returning how long the primary took.
#[cfg(unix)]
fn wait_for_silent_client_cut_off(path: &Path, bound: Duration) -> Duration {
    let mut stream = UnixStream::connect(path).unwrap();
    stream.set_read_timeout(Some(bound)).unwrap();
    let started = Instant::now();
    let mut byte = [0u8; 1];
    match stream.read(&mut byte) {
        Ok(0) => started.elapsed(),
        Ok(_) => panic!("the primary must not send data to a silent client"),
        Err(error) => panic!("silent client was not cut off within {bound:?}: {error}"),
    }
}

/// Windows counterpart of the Unix helper: polls the non-blocking pipe until
/// the primary closes it (a broken pipe surfaces as an error) or `bound`
/// elapses.
#[cfg(windows)]
fn wait_for_silent_client_cut_off(path: &Path, bound: Duration) -> Duration {
    use interprocess::{
        ConnectWaitMode,
        os::windows::named_pipe::{DuplexPipeStream, pipe_mode},
    };

    let stream = DuplexPipeStream::<pipe_mode::Bytes>::connect_by_path_with_wait_mode(
        path,
        ConnectWaitMode::Timeout(WAIT),
    )
    .unwrap();
    stream.set_nonblocking(true).unwrap();
    let started = Instant::now();
    let deadline = started + bound;
    let mut reader = &stream;
    let mut byte = [0u8; 1];
    loop {
        match reader.read(&mut byte) {
            Ok(0) => {
                assert!(
                    Instant::now() < deadline,
                    "silent client was not cut off within {bound:?}"
                );
                thread::sleep(Duration::from_millis(5));
            }
            Ok(_) => panic!("the primary must not send data to a silent client"),
            Err(error)
                if error.kind() == std::io::ErrorKind::WouldBlock
                    || error.raw_os_error() == Some(232) =>
            {
                assert!(
                    Instant::now() < deadline,
                    "silent client was not cut off within {bound:?}"
                );
                thread::sleep(Duration::from_millis(5));
            }
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return started.elapsed(),
        }
    }
}

#[test]
fn second_launch_forwards_args_and_primary_receives_them() {
    let endpoint = Endpoint::new("si-forward");
    let socket = endpoint.path();
    let (handle, received) = start_primary(socket, &["app://note/1".to_owned()]);
    #[cfg(unix)]
    assert!(socket.exists(), "primary creates the socket file");

    let forwarded = forward(socket, &["app://note/2".to_owned(), "--flag".to_owned()]);
    assert!(matches!(forwarded, Acquire::Forwarded));
    assert_eq!(
        received.recv_timeout(WAIT).unwrap(),
        vec!["app://note/2".to_owned(), "--flag".to_owned()]
    );

    // The primary keeps serving later launches.
    assert!(matches!(
        forward(socket, &["app://new?title=Hi".to_owned()]),
        Acquire::Forwarded
    ));
    assert_eq!(
        received.recv_timeout(WAIT).unwrap(),
        vec!["app://new?title=Hi".to_owned()]
    );

    drop(handle);
    #[cfg(unix)]
    assert!(!socket.exists(), "the primary removes its socket on drop");
    let (again, _) = start_primary(socket, &[]);
    drop(again);
}

#[cfg(unix)]
#[test]
fn stale_socket_file_is_reclaimed_by_the_next_launch() {
    let endpoint = Endpoint::new("si-stale");
    let socket = endpoint.path();
    {
        let _stale = UnixListener::bind(socket).unwrap();
    } // dropping the listener leaves the socket file behind
    assert!(socket.exists(), "stale socket file survives");

    let (handle, received) = start_primary(socket, &[]);
    assert!(matches!(
        forward(socket, &["app://note/7".to_owned()]),
        Acquire::Forwarded
    ));
    assert_eq!(
        received.recv_timeout(WAIT).unwrap(),
        vec!["app://note/7".to_owned()]
    );
    drop(handle);
}

#[cfg(windows)]
#[test]
fn name_is_released_when_primary_is_dropped() {
    let endpoint = Endpoint::new("si-release");
    let socket = endpoint.path();
    let (handle, received) = start_primary(socket, &[]);
    assert!(matches!(
        forward(socket, &["app://note/3".to_owned()]),
        Acquire::Forwarded
    ));
    assert_eq!(
        received.recv_timeout(WAIT).unwrap(),
        vec!["app://note/3".to_owned()]
    );
    drop(handle);

    // Dropping the handle closes the pipe, so the name is free again.
    let (again, received) = start_primary(socket, &[]);
    assert!(matches!(
        forward(socket, &["app://note/4".to_owned()]),
        Acquire::Forwarded
    ));
    assert_eq!(
        received.recv_timeout(WAIT).unwrap(),
        vec!["app://note/4".to_owned()]
    );
    drop(again);
}

#[test]
fn concurrent_launches_elect_one_primary_and_forward_the_rest() {
    let endpoint = Endpoint::new("si-concurrent");
    let socket = Arc::new(endpoint.path().to_path_buf());
    let launch_count = 8;
    let start_line = Arc::new(Barrier::new(launch_count));
    let forwarded_done = Arc::new((Mutex::new(0usize), Condvar::new()));
    let (messages, received) = mpsc::channel();
    let roles = Arc::new(Mutex::new(Vec::new()));

    let threads: Vec<_> = (0..launch_count)
        .map(|index| {
            let socket = Arc::clone(&socket);
            let start_line = Arc::clone(&start_line);
            let forwarded_done = Arc::clone(&forwarded_done);
            let messages = messages.clone();
            let roles = Arc::clone(&roles);
            thread::spawn(move || {
                let args = vec![format!("launch-{index}")];
                start_line.wait();
                match SingleInstance::acquire(&socket, &args).unwrap() {
                    Acquire::Primary(server) => {
                        let handle = server
                            .start(move |message| {
                                messages.send(message).unwrap();
                            })
                            .unwrap();
                        roles.lock().unwrap().push((index, true));
                        let (done, wake) = &*forwarded_done;
                        let guard = done.lock().unwrap();
                        let (guard, timed_out) = wake
                            .wait_timeout_while(guard, WAIT, |done| *done < launch_count - 1)
                            .unwrap();
                        drop(guard);
                        assert!(
                            !timed_out.timed_out(),
                            "not every forwarded launch finished"
                        );
                        drop(handle);
                    }
                    Acquire::Forwarded => {
                        roles.lock().unwrap().push((index, false));
                        let (done, wake) = &*forwarded_done;
                        *done.lock().unwrap() += 1;
                        wake.notify_all();
                    }
                }
            })
        })
        .collect();
    for thread in threads {
        thread.join().unwrap();
    }

    let roles = roles.lock().unwrap().clone();
    let primaries: Vec<_> = roles.iter().filter(|(_, primary)| *primary).collect();
    assert_eq!(primaries.len(), 1, "exactly one launch wins the socket");

    let primary = primaries[0].0;
    let mut forwarded: Vec<String> = roles
        .iter()
        .filter(|(index, _)| *index != primary)
        .map(|(index, _)| format!("launch-{index}"))
        .collect();
    forwarded.sort();
    let mut received_messages: Vec<Vec<String>> = received.try_iter().collect();
    received_messages.sort();
    let expected: Vec<Vec<String>> = forwarded.into_iter().map(|arg| vec![arg]).collect();
    assert_eq!(received_messages, expected);
}

#[test]
fn malformed_requests_are_rejected_without_killing_the_listener() {
    let endpoint = Endpoint::new("si-malformed");
    let socket = endpoint.path();
    let (handle, received) = start_primary(socket, &[]);

    let reply = raw_request(socket, b"not json\n");
    assert_eq!(reply["ok"], false);
    assert!(reply["error"].as_str().is_some());

    // A request without the required `args` field is rejected too.
    let reply = raw_request(socket, b"{\"other\":[]}\n");
    assert_eq!(reply["ok"], false);

    // The listener keeps serving valid launches afterwards.
    assert!(matches!(
        forward(socket, &["app://note/9".to_owned()]),
        Acquire::Forwarded
    ));
    assert_eq!(
        received.recv_timeout(WAIT).unwrap(),
        vec!["app://note/9".to_owned()]
    );
    drop(handle);
}

#[test]
fn silent_client_is_cut_off_and_the_primary_keeps_serving() {
    let endpoint = Endpoint::new("si-silent");
    let socket = endpoint.path();
    let (handle, received) = start_primary(socket, &[]);

    // The protocol timeout is 2 s; allow margin for scheduling on CI runners.
    let bound = Duration::from_millis(4500);
    let cut_off_after = wait_for_silent_client_cut_off(socket, bound);
    assert!(
        cut_off_after <= bound,
        "silent client cut off after {cut_off_after:?}, expected within {bound:?}"
    );

    let started = Instant::now();
    assert!(matches!(
        forward(socket, &["app://note/11".to_owned()]),
        Acquire::Forwarded
    ));
    let forward_elapsed = started.elapsed();
    assert!(
        forward_elapsed < Duration::from_secs(3),
        "forward after the silent client took {forward_elapsed:?}"
    );
    assert_eq!(
        received.recv_timeout(WAIT).unwrap(),
        vec!["app://note/11".to_owned()]
    );
    drop(handle);
}

#[test]
fn oversized_request_gets_an_error_and_the_listener_keeps_serving() {
    let endpoint = Endpoint::new("si-oversize");
    let socket = endpoint.path();
    let (handle, received) = start_primary(socket, &[]);

    let oversized = vec![b'x'; app_core::single_instance::MAX_MESSAGE_BYTES + 4096];
    let reply = raw_request(socket, &oversized);
    assert_eq!(reply["ok"], false);
    let error = reply["error"].as_str().unwrap();
    assert!(
        error.contains(&app_core::single_instance::MAX_MESSAGE_BYTES.to_string()),
        "unexpected error: {error}"
    );

    assert!(matches!(
        forward(socket, &["app://note/12".to_owned()]),
        Acquire::Forwarded
    ));
    assert_eq!(
        received.recv_timeout(WAIT).unwrap(),
        vec!["app://note/12".to_owned()]
    );
    drop(handle);
}

#[cfg(unix)]
#[test]
fn socket_paths_that_cannot_be_created_report_an_error() {
    let dir = ShortDir::new("si-error");
    let blocker = dir.path().join("blocker");
    std::fs::write(&blocker, b"not a directory").unwrap();
    let socket = blocker.join("instance.sock");

    let Err(error) = SingleInstance::acquire(&socket, &[]) else {
        panic!("expected the bind to fail under a regular file");
    };
    let message = error.to_string();
    assert!(
        message.contains("single-instance") || message.contains("socket"),
        "unexpected error message: {message}"
    );
}

#[cfg(windows)]
#[test]
fn invalid_pipe_paths_report_an_error() {
    let too_long = format!(r"\\.\pipe\{}", "a".repeat(250));
    for path in [
        r"C:\temp\instance.sock",
        r"\\.\pipe\",
        r"\\.\pipe\bad\name",
        r"\\server\pipe\name",
        too_long.as_str(),
    ] {
        let Err(error) = SingleInstance::acquire(Path::new(path), &[]) else {
            panic!("expected {path} to be rejected");
        };
        let message = error.to_string();
        assert!(
            message.contains("single-instance"),
            "unexpected error message: {message}"
        );
    }
}

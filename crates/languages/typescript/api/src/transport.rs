//! The JSON-RPC messages of `tsc --api --async`, each after a `Content-Length` header. Requests may
//! come from several threads: the checker works on those of different projects at once, and answers
//! each when it is done.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, BufWriter, Error, ErrorKind, Read, Write};
use std::process::{ChildStdin, ChildStdout};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};

use serde::Deserialize;
use serde_json::value::RawValue;

/// The checker's stdin and stdout.
#[derive(Debug)]
pub(crate) struct Connection {
    input: Mutex<BufWriter<ChildStdin>>,
    /// The number of the last request.
    last: AtomicU64,
    answers: Mutex<Answers>,
    arrived: Condvar,
}

#[derive(Debug)]
struct Answers {
    /// `None` while a request reads, which then reads the answers of all.
    output: Option<BufReader<ChildStdout>>,
    /// The answers that no request has taken yet.
    waiting: HashMap<u64, Answer>,
    /// Why nothing can be read any more, which fails every request: the message that could not be
    /// read may have been the answer of any.
    failed: Option<String>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Answer {
    id: u64,
    result: Option<Box<RawValue>>,
    error: Option<Failure>,
}

#[derive(Debug, Deserialize)]
struct Failure {
    message: String,
}

impl Connection {
    pub(crate) fn new(input: ChildStdin, output: ChildStdout) -> Self {
        Self {
            input: Mutex::new(BufWriter::new(input)),
            last: AtomicU64::new(0),
            answers: Mutex::new(Answers {
                output: Some(BufReader::new(output)),
                waiting: HashMap::new(),
                failed: None,
            }),
            arrived: Condvar::new(),
        }
    }

    /// The JSON the checker answers `method` with; `parameters` are JSON too.
    pub(crate) fn request(&self, method: &str, parameters: &str) -> Result<String, String> {
        let id = self.last.fetch_add(1, Ordering::Relaxed) + 1;
        write(&mut *lock(&self.input), id, method, parameters)
            .map_err(|e| self.failure().unwrap_or_else(|| e.to_string()))?;
        let Answer { result, error, .. } = self.answer(id)?;
        match error {
            Some(error) => Err(error.message),
            None => {
                Ok(result.map_or_else(|| "null".to_owned(), |json| String::from(Box::from(json))))
            }
        }
    }

    fn answer(&self, id: u64) -> Result<Answer, String> {
        let mut answers = lock(&self.answers);
        loop {
            if let Some(answer) = answers.waiting.remove(&id) {
                return Ok(answer);
            }
            if let Some(why) = &answers.failed {
                return Err(why.clone());
            }
            if let Some(mut output) = answers.output.take() {
                drop(answers);
                let read = read(&mut output);
                answers = lock(&self.answers);
                answers.output = Some(output);
                match read {
                    Ok(answer) => drop(answers.waiting.insert(answer.id, answer)),
                    Err(e) => answers.failed = Some(e.to_string()),
                }
                self.arrived.notify_all();
            } else {
                answers = (self.arrived.wait(answers)).unwrap_or_else(PoisonError::into_inner);
            }
        }
    }

    /// Why nothing can be read any more, if so.
    pub(crate) fn failure(&self) -> Option<String> {
        lock(&self.answers).failed.clone()
    }

    /// What the checker still prints until it ends, once a request failed: one without the API
    /// mode prints its usage or errors instead of a message.
    pub(crate) fn printed(&self) -> String {
        let mut printed = Vec::new();
        let output = lock(&self.answers).output.take();
        if let Some(mut output) = output {
            // Best effort: what it printed so far says enough.
            drop(output.read_to_end(&mut printed));
        }
        String::from_utf8_lossy(&printed).trim().to_owned()
    }
}

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Writes the message that asks `method` with `parameters`, which are JSON.
pub(crate) fn write(
    out: &mut impl Write,
    id: u64,
    method: &str,
    parameters: &str,
) -> std::io::Result<()> {
    let start = format!(r#"{{"jsonrpc":"2.0","id":{id},"method":"{method}","params":"#);
    let length = start.len() + parameters.len() + 1;
    write!(out, "Content-Length: {length}\r\n\r\n{start}{parameters}}}")?;
    out.flush()
}

pub(crate) fn read(input: &mut impl BufRead) -> std::io::Result<Answer> {
    let mut length = None;
    let mut line = Vec::new();
    loop {
        line.clear();
        if input.read_until(b'\n', &mut line)? == 0 {
            return Err(ErrorKind::UnexpectedEof.into());
        }
        if let (b"\r\n", Some(length)) = (line.as_slice(), length) {
            let mut body = Vec::new();
            input.take(length).read_to_end(&mut body)?;
            return serde_json::from_slice(&body).map_err(|e| invalid(&e.to_string()));
        }
        let line = String::from_utf8_lossy(&line);
        length = (line.strip_prefix("Content-Length:")).and_then(|value| value.trim().parse().ok());
        if length.is_none() {
            return Err(invalid(&format!("expected a message: {}", line.trim())));
        }
    }
}

fn invalid(why: &str) -> Error {
    Error::new(ErrorKind::InvalidData, why)
}

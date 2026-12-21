//! Send the latest buffer snapshot without blocking Neovim's RPC reader.

use std::sync::mpsc::{self, Sender};
use std::thread::{self, JoinHandle};

pub struct LiveSyncWorker {
    sender: Sender<Option<Vec<String>>>,
    thread: JoinHandle<()>,
}

impl LiveSyncWorker {
    pub fn new(original: String, update: impl Fn(&str) + Send + 'static) -> Self {
        let (sender, receiver) = mpsc::channel::<Option<Vec<String>>>();
        let thread = thread::spawn(move || {
            let mut last = original;
            let mut initial = true;
            while let Ok(Some(mut lines)) = receiver.recv() {
                // Full snapshots supersede each other. Skip stale snapshots
                // accumulated while the browser was processing an update.
                let mut finished = false;
                for newer in receiver.try_iter() {
                    match newer {
                        Some(newer) => lines = newer,
                        None => {
                            finished = true;
                            break;
                        }
                    }
                }
                // Attaching sends the whole buffer. Neovim omits the file's final
                // newline from that snapshot, even when nothing has changed.
                let text = lines.join("\n");
                let unchanged_on_attach = initial && last.strip_suffix('\n') == Some(text.as_str());
                initial = false;
                if text != last && !unchanged_on_attach {
                    update(&text);
                    last = text;
                }
                if finished {
                    break;
                }
            }
        });
        Self { sender, thread }
    }

    pub fn sender(&self) -> Sender<Option<Vec<String>>> {
        self.sender.clone()
    }

    /// Drain the final snapshot before the edit session completes.
    pub fn finish(self) {
        let _ = self.sender.send(None);
        if self.thread.join().is_err() {
            log::error!("Browser live sync worker stopped unexpectedly");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[test]
    fn skips_stale_snapshots_and_drains_final_update() {
        let (started_tx, started_rx) = mpsc::channel();
        let (resume_tx, resume_rx) = mpsc::channel();
        let resume = Mutex::new(resume_rx);
        let seen = Arc::new(Mutex::new(Vec::new()));
        let captured = Arc::clone(&seen);
        let worker = LiveSyncWorker::new(String::new(), move |text| {
            if text == "first" {
                started_tx.send(()).expect("signal start");
                resume.lock().expect("resume lock").recv().expect("resume");
            }
            captured.lock().expect("capture lock").push(text.to_owned());
        });
        let sender = worker.sender();
        sender
            .send(Some(vec!["first".into()]))
            .expect("first update");
        started_rx.recv().expect("worker started");
        for i in 0..100 {
            sender
                .send(Some(vec![i.to_string()]))
                .expect("queue update");
        }
        resume_tx.send(()).expect("release worker");
        worker.finish();
        assert_eq!(*seen.lock().expect("results"), ["first", "99"]);
    }

    #[test]
    fn opening_and_quitting_an_unchanged_buffer_sends_no_update() {
        for text in ["", "a\n\n\nb–c", "a\n\n\nb–c\n"] {
            let (tx, rx) = mpsc::channel();
            let worker = LiveSyncWorker::new(text.into(), move |_| tx.send(()).unwrap());
            let buffer = text.strip_suffix('\n').unwrap_or(text);
            worker
                .sender()
                .send(Some(buffer.split('\n').map(str::to_owned).collect()))
                .unwrap();
            worker.finish();
            assert!(rx.try_recv().is_err());
        }
    }

    #[test]
    fn discard_restores_the_original_after_a_live_edit() {
        let (tx, rx) = mpsc::channel();
        let worker =
            LiveSyncWorker::new("a\n".into(), move |text| tx.send(text.to_owned()).unwrap());
        worker.sender().send(Some(vec!["edited".into()])).unwrap();
        assert_eq!(
            rx.recv_timeout(std::time::Duration::from_secs(2)).unwrap(),
            "edited"
        );
        worker
            .sender()
            .send(Some(vec!["a".into(), String::new()]))
            .unwrap();
        worker.finish();
        assert_eq!(rx.try_recv().unwrap(), "a\n");
    }
}

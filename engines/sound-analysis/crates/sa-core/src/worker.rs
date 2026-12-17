// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*!
The worker thread: every [`TICK`], one `Core::tick`.

OWNERSHIP. The thread owns the `Core` from `start` until `stop` joins it and
takes it back, so everything the core built is freed on the thread that
drops the engine -- the message thread -- not on the worker. Nothing is
shared with it but the stop flag and the handover pointer; the rest crosses
through the core's own rings.

It is not an audio thread: it is woken by a timer, may run late, and catches
up by reading what the buses kept (a bus holds about 2.7 s at 48 kHz).
*/

use core::ptr;
use core::sync::atomic::{AtomicBool, AtomicPtr, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::engine::Core;

/// How often the worker reads the buses.
pub const TICK: Duration = Duration::from_millis(10);

struct Shared {
    stop: AtomicBool,
    /// The core, on its way to the worker once the thread exists.
    core: AtomicPtr<Core>,
}

/* The core crosses as a raw pointer, which the compiler cannot check -- so
 * it is checked here instead. */
const _: fn() = || {
    fn send<T: Send>() {}
    send::<Core>();
};

pub struct Worker {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<Option<Box<Core>>>>,
}

impl Worker {
    /// Start a thread and hand it `core`; the core comes back if the thread
    /// cannot be made.
    pub fn start(core: Box<Core>) -> Result<Worker, Box<Core>> {
        let shared = Arc::new(Shared {
            stop: AtomicBool::new(false),
            core: AtomicPtr::new(ptr::null_mut()),
        });
        let theirs = shared.clone();
        match thread::Builder::new()
            .name("sound-analysis".into())
            .spawn(move || run(&theirs))
        {
            Ok(thread) => {
                shared.core.store(Box::into_raw(core), Ordering::Release);
                thread.thread().unpark();
                Ok(Worker {
                    shared,
                    thread: Some(thread),
                })
            }
            Err(_) => Err(core),
        }
    }

    /// Stop the thread and take the core back; the thread has ended when
    /// this returns.
    pub fn stop(&mut self) -> Option<Box<Core>> {
        let thread = self.thread.take()?;
        self.shared.stop.store(true, Ordering::Release);
        thread.thread().unpark();
        thread.join().ok().flatten()
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        drop(self.stop());
    }
}

fn run(shared: &Shared) -> Option<Box<Core>> {
    lower_priority();
    let mut core = loop {
        let c = shared.core.swap(ptr::null_mut(), Ordering::Acquire);
        if !c.is_null() {
            /* Handed over exactly once, by `start`. */
            break unsafe { Box::from_raw(c) };
        }
        if shared.stop.load(Ordering::Acquire) {
            return None;
        }
        thread::park_timeout(TICK);
    };
    while !shared.stop.load(Ordering::Acquire) {
        let now = core.now();
        core.tick(now);
        thread::park_timeout(TICK);
    }
    Some(core)
}

/*
 * BELOW THE UI. The window's message thread is user-interactive; this is
 * user-initiated -- analysis someone is watching, which must keep up, but
 * never ahead of the window it is drawn in. Elsewhere the default priority.
 */
#[cfg(target_vendor = "apple")]
fn lower_priority() {
    extern "C" {
        fn pthread_set_qos_class_self_np(qos_class: u32, relative_priority: i32) -> i32;
    }
    const QOS_CLASS_USER_INITIATED: u32 = 0x19;
    /* Failure leaves the default priority, which is a working worker. */
    unsafe { pthread_set_qos_class_self_np(QOS_CLASS_USER_INITIATED, 0) };
}

#[cfg(not(target_vendor = "apple"))]
fn lower_priority() {}

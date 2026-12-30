use super::*;

pub(crate) unsafe fn endpoint() -> Option<IAudioEndpointVolume> {
    let en = AUDIO_EN.with_borrow_mut(|en| {
        if en.is_none() {
            *en = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok();
        }
        en.clone()
    })?;
    let Ok(dev) = en.GetDefaultAudioEndpoint(eRender, eConsole) else {
        AUDIO_EN.set(None); // audio service restarted: a new enumerator next time
        EP.set(None);
        OUTPUT_NAME.set(String::new());
        return None;
    };
    let id = winrust_common::audio::dev_id(&dev)?;
    if EP_ID.with_borrow(|cur| *cur != id) || EP.with_borrow(Option::is_none) {
        EP.set(dev.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None).ok());
        OUTPUT_NAME.set(winrust_common::audio::dev_name(&dev));
        EP_ID.set(id);
    }
    EP.with_borrow(Clone::clone)
}

pub(crate) unsafe fn read_volume() {
    if writing() {
        return; // `VOL` already holds the level on its way
    }
    read_volume_here();
    TURN.fetch_add(1, Relaxed);
}

/// The volume into this thread's own `VOL` and `OUTPUT_NAME`.
unsafe fn read_volume_here() {
    let v = endpoint().and_then(|e| Some(((e.GetMasterVolumeLevelScalar().ok()? * 100.0).round() as i32, e.GetMute().ok()?.as_bool())));
    if v.is_none() {
        EP.set(None); // device gone: look the endpoint up again next time
    }
    VOL.set(v.unwrap_or((-1, false)));
}

/// Moves on with every volume this thread read or set itself: an answer asked for before that is out of date.
static TURN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
type Answer = (u32, (i32, bool), String); // the turn it was asked in, the volume, the output device
static ANSWER: std::sync::Mutex<Option<Answer>> = std::sync::Mutex::new(None);

/// Asks the sound device once a second on a thread that stays (its endpoint is kept like the bar's own): the answer takes
/// about 5 ms, a dropped frame, and never comes while the audio service hangs. `take_volume` takes it.
/// The first reading is waited for: the bar must not start with a crossed-out symbol.
pub(crate) unsafe fn poll_volume() {
    use std::sync::mpsc::{SyncSender, sync_channel};
    thread_local!(static ASK: RefCell<Option<SyncSender<u32>>> = const { RefCell::new(None) });
    if ASK.with_borrow(Option::is_none) {
        read_volume();
        let (tx, rx) = sync_channel::<u32>(1);
        let started = crate::shared::spawn(move || {
            _ = CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
            let mut last = None;
            while let Ok(turn) = rx.recv() {
                read_volume_here();
                let now = (turn, VOL.get(), OUTPUT_NAME.with_borrow(Clone::clone));
                if last.as_ref() != Some(&now) {
                    *ANSWER.lock().unwrap() = Some(now.clone());
                    last = Some(now);
                    PostMessageW(BAR.load(Relaxed) as HWND, VOLUME_READ, 0, 0);
                }
            }
        });
        if started {
            ASK.set(Some(tx));
        }
        return;
    }
    ASK.with_borrow(|a| a.as_ref().map(|tx| tx.try_send(TURN.load(Relaxed)))); // full: still at the last question
}

pub(crate) fn take_volume() {
    if let Some((turn, vol, name)) = ANSWER.lock().unwrap().take() {
        if turn == TURN.load(Relaxed) && !writing() {
            VOL.set(vol);
            OUTPUT_NAME.set(name);
        }
    }
}

/// The levels on their way to the sound device. Some drivers (a headset's own volume over its dongle) take long over each
/// one, so a thread that stays writes them: the slider follows the pointer, and of the levels a drag passes while one is
/// being written only the last is written next.
struct Writes {
    next: Option<(i32, bool)>, // the level to write and whether to mute
    busy: bool,                // one is being written
}

impl Writes {
    fn pending(&self) -> bool { self.busy || self.next.is_some() }

    fn take(&mut self) -> Option<(i32, bool)> {
        let w = self.next.take();
        self.busy = w.is_some();
        w
    }
}

static WRITES: (std::sync::Mutex<Writes>, std::sync::Condvar) = (std::sync::Mutex::new(Writes { next: None, busy: false }), std::sync::Condvar::new());

/// A level is still on its way: what the device tells until then is the old one.
fn writing() -> bool {
    WRITES.0.lock().unwrap().pending()
}

unsafe fn write_here(v: i32, mute: bool) {
    let Some(e) = endpoint() else { return };
    let set = e.SetMasterVolumeLevelScalar(v as f32 / 100.0, null()).is_ok();
    // some drivers still play at 0 (#340)
    let muted = e.GetMute().is_ok_and(|m| m.as_bool() == mute) || e.SetMute(mute, null()).is_ok();
    if !set || !muted {
        EP.set(None); // device gone: look the endpoint up again next time
    }
}

fn writer() {
    unsafe { _ = CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) };
    let mut w = WRITES.0.lock().unwrap();
    loop {
        let Some((v, mute)) = w.take() else {
            w = WRITES.1.wait(w).unwrap();
            continue;
        };
        drop(w);
        unsafe { write_here(v, mute) };
        TURN.fetch_add(1, Relaxed); // an answer read before this level is out of date
        w = WRITES.0.lock().unwrap();
        w.busy = false;
    }
}

/// When the bar itself last changed the volume (a key, the wheel, the slider).
static SET_AT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub(crate) fn bar_set_volume_lately() -> bool {
    unsafe { GetTickCount64() }.saturating_sub(SET_AT.load(Relaxed)) < 1000
}

pub(crate) unsafe fn set_volume(v: i32) {
    SET_AT.store(GetTickCount64(), Relaxed);
    static STARTED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if VOL.get().0 < 0 {
        read_volume();
        if VOL.get().0 < 0 {
            return; // no sound device
        }
    }
    let v = v.clamp(0, 100);
    if *STARTED.get_or_init(|| crate::shared::spawn(writer)) {
        WRITES.0.lock().unwrap().next = Some((v, v == 0));
        WRITES.1.notify_one();
    } else {
        write_here(v, v == 0);
    }
    VOL.set((v, v == 0));
    TURN.fetch_add(1, Relaxed);
}

pub(crate) unsafe fn add_volume(delta: i32) {
    if !writing() {
        read_volume(); // from the device itself, not the last poll: it may be up to a second old or from the previous device
    }
    if VOL.get().0 >= 0 {
        set_volume(VOL.get().0 + delta);
    }
}

pub(crate) unsafe fn toggle_mute() {
    if let Some(e) = endpoint() {
        let muted = e.GetMute().map(|m| m.as_bool()).unwrap_or(VOL.get().1);
        let _ = e.SetMute(!muted, null());
        read_volume();
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drag_writes_only_the_last_level_it_reached() {
        let mut w = Writes { next: None, busy: false };
        assert!(!w.pending());
        w.next = Some((10, false));
        assert_eq!(w.take(), Some((10, false)));
        assert!(w.pending()); // still being written
        w.next = Some((20, false));
        w.next = Some((30, false));
        w.busy = false;
        assert_eq!(w.take(), Some((30, false)));
        w.busy = false;
        assert_eq!((w.take(), w.pending()), (None, false));
    }
}

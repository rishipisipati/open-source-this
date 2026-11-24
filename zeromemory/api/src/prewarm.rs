//! Boot-time prewarm: once the voice engine reports its models loaded (local mode), render every
//! voice's preview phrase and every persona's greeting with `cache: true`, so the voice engine
//! keeps them on disk. Previews then play instantly and a call's greeting starts at once; after the
//! first boot every render is a cache hit. Only configuration text is rendered here, never anything
//! said in a call. Re-run (coalesced) after a persona or voice changes.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use futures_util::StreamExt;

use crate::call::reply::fixed_sentences;
use crate::domain::voice::PREVIEW_TEXT;
use crate::config::EngineMode;
use crate::engine::{Tts, VoiceSpec};
use crate::http::voices::voice_spec;
use crate::http::AppState;
use crate::store::{personas, users, voices};

static RUNNING: AtomicBool = AtomicBool::new(false);
static DIRTY: AtomicBool = AtomicBool::new(false);
/// Expressiveness the Voices screen previews with by default.
const PREVIEW_EXPRESSIVENESS: f64 = 0.5;

/// Watch the voice engine: whenever it becomes ready (boot, restart, mode switch to local),
/// prewarm everything once.
pub fn spawn_watcher(st: AppState) {
    tokio::spawn(async move {
        let mut warmed = false;
        let mut tick = tokio::time::interval(Duration::from_secs(5));
        loop {
            tick.tick().await;
            if st.mode.get() != EngineMode::Local {
                warmed = false;
                continue;
            }
            let ready = matches!(st.engines.voice.health().await, Ok(h) if h.stt.ready && h.tts.ready);
            if ready && !warmed {
                kick(st.clone());
            }
            warmed = ready;
        }
    });
}

/// Prewarm now (or again right after the run in progress). Cheap when everything is cached.
pub fn kick(st: AppState) {
    if st.mode.get() != EngineMode::Local {
        return;
    }
    DIRTY.store(true, Ordering::SeqCst);
    if RUNNING.swap(true, Ordering::SeqCst) {
        return; // the running pass loops once more
    }
    tokio::spawn(async move {
        while DIRTY.swap(false, Ordering::SeqCst) {
            run(&st).await;
        }
        RUNNING.store(false, Ordering::SeqCst);
    });
}

async fn run(st: &AppState) {
    let t0 = Instant::now();
    let tts = st.engines.for_mode(EngineMode::Local).tts;
    let (mut rendered, mut failed) = (0u32, 0u32);
    let ids = match users::all_ids(&st.pool).await {
        Ok(v) => v,
        Err(_) => {
            tracing::warn!("prewarm skipped: database unavailable");
            return;
        }
    };
    for uid in ids {
        if let Ok(list) = voices::list(&st.pool, uid).await {
            for v in list {
                if let Ok(Some(mut spec)) = voice_spec(st, uid, v.id, PREVIEW_EXPRESSIVENESS).await {
                    spec.cache = true;
                    tally(render(tts.as_ref(), PREVIEW_TEXT, &spec).await, &mut rendered, &mut failed);
                }
            }
        }
        if let Ok(list) = personas::list(&st.pool, uid).await {
            for p in list {
                if p.greeting.trim().is_empty() {
                    continue;
                }
                if let Ok(Some(mut spec)) = voice_spec(st, uid, p.voice_id, p.expressiveness).await {
                    spec.cache = true;
                    for s in fixed_sentences(&p.greeting) {
                        tally(render(tts.as_ref(), &s, &spec).await, &mut rendered, &mut failed);
                    }
                }
            }
        }
    }
    tracing::info!(rendered, failed, ms = t0.elapsed().as_millis() as u64, "prewarm_done");
}

fn tally(ok: bool, rendered: &mut u32, failed: &mut u32) {
    if ok {
        *rendered += 1;
    } else {
        *failed += 1;
    }
}

/// Render one cacheable request and discard the audio (the engine keeps it).
async fn render(tts: &dyn Tts, text: &str, spec: &VoiceSpec) -> bool {
    let Ok(mut stream) = tts.synth(text, spec).await else { return false };
    while let Some(chunk) = stream.next().await {
        if chunk.is_err() {
            return false;
        }
    }
    true
}

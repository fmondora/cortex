//! Attività di un terminale e decisione «ti aspetta» (porta di `TerminalActivity.swift`), più il
//! riconoscimento della campanella nei byte del PTY. Funzioni pure, testate.
//!
//! Un agente che suona la campanella (BEL) o resta in silenzio 8 s dopo aver prodotto output è «in
//! attesa di te». La Shell non genera mai Attenzioni. In T2 si emette solo l'evento
//! `terminal-activity`; la lista delle Attenzioni arriva in T3.

use std::time::Duration;

pub const SILENCE: Duration = Duration::from_secs(8);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Phase {
    #[default]
    Idle,
    Active,
    Waiting,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    Output,
    Bell,
    SilenceElapsed,
    UserInput,
    Shown,
    Exited,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Effects {
    pub arm_silence_timer: bool,
    pub cancel_silence_timer: bool,
    pub raise_attention: bool,
    pub resolve_attention: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TerminalActivity {
    pub phase: Phase,
}

impl TerminalActivity {
    pub fn handle(&mut self, event: Event, is_agent: bool, focused_and_visible: bool) -> Effects {
        let mut fx = Effects::default();
        match event {
            Event::Output => {
                self.phase = Phase::Active;
                fx.arm_silence_timer = true;
            }
            Event::SilenceElapsed => {
                // Solo dopo dell'output: un terminale mai parlato non «aspetta».
                if self.phase != Phase::Active {
                    return Effects::default();
                }
                self.phase = Phase::Waiting;
                fx.raise_attention = is_agent && !focused_and_visible;
            }
            Event::Bell => {
                self.phase = Phase::Waiting;
                fx.raise_attention = is_agent && !focused_and_visible;
            }
            Event::UserInput => {
                self.phase = Phase::Idle;
                fx.resolve_attention = true;
            }
            Event::Shown => fx.resolve_attention = true,
            Event::Exited => {
                self.phase = Phase::Idle;
                fx.cancel_silence_timer = true;
                fx.resolve_attention = true;
            }
        }
        fx
    }
}

/// Trova la campanella vera nei byte (BEL fuori da OSC, DCS, APC, PM, SOS: lì BEL chiude la
/// stringa, non suona). Lo stato attraversa i blocchi letti.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BellScanner {
    state: ScanState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum ScanState {
    #[default]
    Ground,
    Escape,
    /// Dentro una stringa di controllo (OSC, DCS…).
    Str,
    /// ESC dentro una stringa: `ESC \` la chiude.
    StrEscape,
}

impl BellScanner {
    /// Vero se nel blocco c'è almeno una campanella.
    pub fn scan(&mut self, bytes: &[u8]) -> bool {
        let mut bell = false;
        for &b in bytes {
            self.state = match (self.state, b) {
                (ScanState::Ground, 0x07) => {
                    bell = true;
                    ScanState::Ground
                }
                (ScanState::Ground, 0x1b) => ScanState::Escape,
                (ScanState::Ground, _) => ScanState::Ground,
                (ScanState::Escape, b']' | b'P' | b'_' | b'^' | b'X') => ScanState::Str,
                (ScanState::Escape, 0x1b) => ScanState::Escape,
                (ScanState::Escape, _) => ScanState::Ground,
                (ScanState::Str, 0x07) => ScanState::Ground,
                (ScanState::Str, 0x1b) => ScanState::StrEscape,
                (ScanState::Str, _) => ScanState::Str,
                (ScanState::StrEscape, b'\\') => ScanState::Ground,
                (ScanState::StrEscape, 0x1b) => ScanState::StrEscape,
                (ScanState::StrEscape, _) => ScanState::Str,
            };
        }
        bell
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn campanella_solo_per_gli_agenti_non_a_schermo() {
        let mut a = TerminalActivity::default();
        assert!(a.handle(Event::Bell, true, false).raise_attention);
        assert_eq!(a.phase, Phase::Waiting);
        let mut f = TerminalActivity::default();
        assert!(!f.handle(Event::Bell, true, true).raise_attention);
        let mut s = TerminalActivity::default();
        assert!(!s.handle(Event::Bell, false, false).raise_attention);
    }

    #[test]
    fn silenzio_dopo_output_vuol_dire_attesa() {
        let mut a = TerminalActivity::default();
        assert_eq!(
            a.handle(Event::SilenceElapsed, true, false),
            Effects::default()
        );
        assert!(a.handle(Event::Output, true, false).arm_silence_timer);
        assert!(a.handle(Event::SilenceElapsed, true, false).raise_attention);
        assert_eq!(
            a.handle(Event::SilenceElapsed, true, false),
            Effects::default()
        );
    }

    #[test]
    fn digitare_o_tornare_risolve() {
        let mut a = TerminalActivity::default();
        a.handle(Event::Bell, true, false);
        assert!(a.handle(Event::UserInput, true, true).resolve_attention);
        assert_eq!(a.phase, Phase::Idle);
        a.handle(Event::Bell, true, false);
        assert!(a.handle(Event::Shown, true, true).resolve_attention);
        let e = a.handle(Event::Exited, true, false);
        assert!(e.cancel_silence_timer && e.resolve_attention);
    }

    #[test]
    fn bel_dentro_osc_non_suona() {
        let mut s = BellScanner::default();
        assert!(!s.scan(b"\x1b]0;titolo\x07testo"));
        assert!(s.scan(b"ciao\x07"));
        // OSC spezzato fra due blocchi, chiuso da ST.
        assert!(!s.scan(b"\x1b]2;tit"));
        assert!(!s.scan(b"olo\x07"));
        assert!(!s.scan(b"\x1b]2;x\x1b\\"));
        assert!(s.scan(b"\x07"));
    }
}

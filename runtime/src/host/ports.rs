//! Hardware ports, for code that was brought over from DOS and still talks to
//! the PC's hardware with `in` and `out`.
//!
//! Only what a game is seen to use is here. A port nobody answers reads as all
//! ones, as an empty bus does, and is named once in the log.

use crate::cpu::Cpu;
use std::time::Duration;

/// The VGA's status register. Bit 3 is set while the picture's beam travels
/// back to the top, and games wait for it to time their frames.
const VGA_STATUS: u16 = 0x3da;
const VERTICAL_RETRACE: u32 = 8;
const DISPLAY_ENABLE: u32 = 1;
/// A VGA drew 640x480 sixty times a second, and the way back took about a
/// twentieth of that.
const REFRESH: Duration = Duration::from_micros(16_667);
const RETRACE: Duration = Duration::from_micros(800);
/// One line at 31.5 kHz, and the part of it that's blank.
const LINE: Duration = Duration::from_nanos(31_778);
const HORIZONTAL_BLANK: Duration = Duration::from_nanos(6_000);
/// The longest one read sleeps. A game waiting for the retrace reads the port
/// in a loop, and would otherwise keep a processor busy doing so.
const LONGEST_SLEEP: Duration = Duration::from_millis(1);
/// How many reads in a row see a horizontal blank, and how many at least see
/// the vertical retrace. Z measures a blank at start-up by counting such reads,
/// and later takes a run of four times as many for the retrace. On a VGA the
/// retrace is 133 blanks long, whatever the processor's speed. By the clock it
/// isn't: the count of a blank went with how fast the host ran reads, and one
/// that was taken in the retrace instead (a read that sleeps lands in it, as
/// often as not) was 4 x thousands, which no later retrace ever supplied, so
/// every wait for the picture's start looped for ever.
const BLANK_READS: u32 = 8;
const RETRACE_READS: u32 = 1000;

fn log_once(port: u16, action: &str) {
    static SEEN: std::sync::Mutex<Vec<(u16, bool)>> = std::sync::Mutex::new(Vec::new());
    let key = (port, action == "read");
    let mut seen = SEEN.lock().unwrap();
    if !seen.contains(&key) {
        seen.push(key);
        println!("port {port:#x} was {action}, and the runtime has nothing there");
    }
}

pub fn read(cpu: &mut Cpu, port: u16, size: u32) -> u32 {
    if let Some(value) = super::pc::read(cpu, port).or_else(|| super::vga::read(cpu, port)) {
        return value;
    }
    match port {
        VGA_STATUS => {
            let period = REFRESH.as_nanos() as u64;
            let phase = Duration::from_nanos(cpu.host.started.elapsed().as_nanos() as u64 % period);
            match status_at(&mut cpu.host.vga_status, phase) {
                Status::Now(value) => value,
                Status::WaitForBlank(wait) => {
                    // Sleep towards the next blank, so a waiting loop costs little.
                    super::sleep(cpu, wait.min(LONGEST_SLEEP));
                    // The wait is over, so it is the blank now, however late the
                    // sleep woke up. It overshoots by the timer's slack, much the
                    // same each time, and a blank by the clock is 6 us of a line's
                    // 32: answering from the clock could miss it at every read.
                    // This read is the one before it: the blank is what the
                    // next reads see, and it ends again after its own reads.
                    cpu.host.vga_status.start_blank();
                    0
                }
            }
        }
        _ => {
            log_once(port, "read");
            u32::MAX >> (32 - size * 8)
        }
    }
}

/// Where the status port is in a blank or the retrace, counted in reads.
#[derive(Default)]
pub struct StatusPort {
    blank_reads: u32,
    retrace_reads: u32,
}

impl StatusPort {
    /// A blank begins with the read that ended a wait for it.
    fn start_blank(&mut self) {
        self.blank_reads = BLANK_READS;
    }
}

/// What a read of the VGA status port gives.
#[derive(Debug, PartialEq)]
enum Status {
    /// This value, with no wait.
    Now(u32),
    /// Nothing is blank yet: the time until the next horizontal blank.
    WaitForBlank(Duration),
}

/// The status port `phase` into a refresh. A blank or the retrace that begins
/// lasts for its number of reads and, for the retrace, at least as long as
/// the clock says.
fn status_at(state: &mut StatusPort, phase: Duration) -> Status {
    if state.retrace_reads > 0 {
        state.retrace_reads -= 1;
        return Status::Now(VERTICAL_RETRACE | DISPLAY_ENABLE);
    }
    if state.blank_reads > 0 {
        state.blank_reads -= 1;
        return Status::Now(DISPLAY_ENABLE);
    }
    if phase >= REFRESH - RETRACE {
        state.retrace_reads = RETRACE_READS - 1;
        return Status::Now(VERTICAL_RETRACE | DISPLAY_ENABLE);
    }
    // Bit 0 is also set in each line's horizontal blank, which some games wait
    // for between palette writes (Z's fades, 0x8265b).
    // A blank always begins with a read that waited for it, even when the clock
    // is in one: a blank by the clock lasts as many reads as the host does in
    // 6 us, which is what Z's start-up measure must not see.
    let line = Duration::from_nanos(phase.as_nanos() as u64 % LINE.as_nanos() as u64);
    Status::WaitForBlank((LINE - HORIZONTAL_BLANK).saturating_sub(line))
}

pub fn write(cpu: &mut Cpu, port: u16, size: u32, value: u32) {
    if super::pc::write(cpu, port, value) || super::vga::write(cpu, port, size, value) {
        return;
    }
    log_once(port, "written");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn micros(value: f64) -> Duration {
        Duration::from_secs_f64(value / 1_000_000.0)
    }

    /// A game's loops on a clock the test moves: every read takes `cost`, and a
    /// sleep takes its time plus `slack`, as a real one does.
    struct Machine {
        now: Duration,
        cost: Duration,
        slack: Duration,
        state: StatusPort,
    }

    impl Machine {
        fn new(start: Duration, cost: Duration, slack: Duration) -> Machine {
            Machine { now: start, cost, slack, state: StatusPort::default() }
        }

        fn read(&mut self) -> u32 {
            self.now += self.cost;
            let phase = Duration::from_nanos(self.now.as_nanos() as u64 % REFRESH.as_nanos() as u64);
            match status_at(&mut self.state, phase) {
                Status::Now(value) => value,
                Status::WaitForBlank(wait) => {
                    self.now += wait + self.slack;
                    self.state.start_blank();
                    0
                }
            }
        }

        /// Z's start-up measurement of a blank (0x10724a7): wait for the
        /// retrace to begin and end, then count the reads that see the next
        /// blank, and keep four times that.
        fn calibrate(&mut self) -> u32 {
            while self.read() & VERTICAL_RETRACE == 0 {}
            while self.read() & VERTICAL_RETRACE != 0 {}
            let mut left = 0xffffu32;
            loop {
                let seen = self.read() & DISPLAY_ENABLE;
                left -= 1;
                if left == 0 || seen == 0 {
                    break;
                }
            }
            left = 0xffff;
            while self.read() & DISPLAY_ENABLE == 0 {}
            loop {
                let seen = self.read() & DISPLAY_ENABLE;
                left -= 1;
                if left == 0 || seen == 0 {
                    break;
                }
            }
            // `neg ax` of what is left of the count, times four.
            (0xffff - left + 1) * 4
        }

        /// Z's wait for the picture's start (0x1071712): the bit must stay set
        /// for as many reads as measured. Returns how long that took, or None
        /// if it didn't within a second.
        fn wait_for_retrace(&mut self, threshold: u32) -> Option<Duration> {
            let started = self.now;
            while self.now - started < Duration::from_secs(1) {
                while self.read() & DISPLAY_ENABLE == 0 {}
                let mut left = threshold;
                loop {
                    let seen = self.read() & DISPLAY_ENABLE;
                    left -= 1;
                    if left == 0 || seen == 0 {
                        // Done if the bit is still set, as `loopnz` ends it.
                        if seen != 0 {
                            return Some(self.now - started);
                        }
                        break;
                    }
                }
            }
            None
        }
    }

    #[test]
    fn the_wait_for_the_picture_works_however_fast_or_slow_reads_are_at_start_and_later() {
        // The reads of the start-up measurement ran about as fast as the host
        // can (0.14 us); later ones take as long as a service call, a sleep or
        // a busy machine make them. A VGA had no such difference.
        for cost_at_start in [0.05, 0.14, 1.7, 20.0] {
            for slack in [0.0, 20.0, 57.0, 90.0] {
                for start in [0.0, 3_000.0, 9_999.0, 15_900.0] {
                    let mut machine = Machine::new(micros(start), micros(cost_at_start), micros(slack));
                    let threshold = machine.calibrate();
                    assert!(threshold >= 4 && threshold <= 4 * (BLANK_READS + 1), "measured {threshold} (cost {cost_at_start}, slack {slack}, start {start})");
                    for cost_later in [0.05, 0.14, 1.7, 20.0, 60.0] {
                        machine.cost = micros(cost_later);
                        let took = machine.wait_for_retrace(threshold);
                        assert!(
                            took.is_some_and(|took| took < Duration::from_millis(100)),
                            "no retrace seen: start-up reads {cost_at_start} us, later {cost_later} us, slack {slack}, start {start} ({took:?})"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn a_blank_waited_for_is_seen_by_the_first_read_whatever_the_sleeps_overshoot() {
        for slack in (0..200).step_by(3) {
            for start in (0..1000).step_by(7) {
                let mut machine = Machine::new(micros(start as f64 * 13.0), micros(0.5), micros(slack as f64));
                let mut reads = 0;
                while machine.read() & DISPLAY_ENABLE == 0 {
                    reads += 1;
                    assert!(reads < 3, "slack {slack} us, start {start}: still waiting");
                }
            }
        }
    }

    #[test]
    fn a_blank_and_the_retrace_end_after_their_reads() {
        let mut machine = Machine::new(micros(100.0), micros(0.5), micros(40.0));
        let seen: Vec<u32> = (0..12).map(|_| machine.read()).collect();
        // The read that waited, then the blank's own.
        assert_eq!(seen[0], 0, "{seen:?}");
        let blank = seen[1..].iter().take_while(|&&value| value & DISPLAY_ENABLE != 0).count();
        assert_eq!(blank as u32, BLANK_READS, "{seen:?}");
        // A loop that waits for the retrace to end sees it do so.
        let mut machine = Machine::new(REFRESH - micros(100.0), micros(0.5), micros(0.0));
        let mut reads = 0;
        while machine.read() & VERTICAL_RETRACE != 0 {
            reads += 1;
            assert!(reads < 10 * RETRACE_READS, "the retrace never ended");
        }
        assert!(reads >= RETRACE_READS, "the retrace lasted {reads} reads");
    }

    #[test]
    fn the_retrace_is_read_as_before_by_the_clock() {
        let mut state = StatusPort::default();
        assert_eq!(status_at(&mut state, REFRESH - micros(1.0)), Status::Now(VERTICAL_RETRACE | DISPLAY_ENABLE));
        let mut state = StatusPort::default();
        assert_eq!(status_at(&mut state, LINE - micros(1.0)), Status::WaitForBlank(Duration::ZERO));
        let mut state = StatusPort::default();
        assert_eq!(status_at(&mut state, micros(10.0)), Status::WaitForBlank(LINE - HORIZONTAL_BLANK - micros(10.0)));
    }
}

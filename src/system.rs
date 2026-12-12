use rustix::io::Errno;
use rustix::time::{
    ClockId, Itimerspec, TimerfdClockId, TimerfdFlags, TimerfdTimerFlags, Timespec, clock_gettime,
    timerfd_create, timerfd_settime,
};
use std::fs::{self, File};
use std::io::Read;
use std::os::fd::OwnedFd;
use time::OffsetDateTime;

use crate::error::LeanbarError;

#[derive(Clone, Copy, PartialEq)]
pub struct Clock {
    pub hour: u8,
    pub minute: u8,
}

#[derive(Clone, Copy, PartialEq)]
pub struct Date {
    pub day: u8,
    pub month: u8,
    pub year: u8,
}

#[derive(Clone, Copy, PartialEq)]
pub struct Battery {
    pub percent: u8,
    pub state: u8, // 0: Unknown, 1: Discharging, 2: Charging, 3: Full
    pub estimate_m: u16,
}

pub fn has_battery() -> bool {
    fs::metadata("/sys/class/power_supply/BAT0/capacity").is_ok()
}

pub fn create_minute_timer() -> Result<OwnedFd, LeanbarError> {
    let fd = timerfd_create(
        TimerfdClockId::Realtime,
        TimerfdFlags::CLOEXEC | TimerfdFlags::NONBLOCK,
    )?;
    arm_minute_timer(&fd)?;
    Ok(fd)
}

fn arm_minute_timer(fd: &OwnedFd) -> Result<(), LeanbarError> {
    let next_minute = (clock_gettime(ClockId::Realtime).tv_sec / 60 + 1) * 60;
    let spec = Itimerspec {
        it_value: Timespec {
            tv_sec: next_minute,
            tv_nsec: 5_000_000,
        },
        it_interval: Timespec {
            tv_sec: 60,
            tv_nsec: 0,
        },
    };
    timerfd_settime(
        fd,
        TimerfdTimerFlags::ABSTIME | TimerfdTimerFlags::CANCEL_ON_SET,
        &spec,
    )?;
    Ok(())
}

/// Drain the timerfd. Re-arms automatically if the system clock jumped (`ECANCELED`).
pub fn drain_timer(fd: &OwnedFd) -> Result<bool, LeanbarError> {
    let mut buf = [0u8; 8];
    match rustix::io::read(fd, &mut buf) {
        Ok(_) => Ok(true),
        Err(Errno::CANCELED) => {
            arm_minute_timer(fd)?;
            Ok(true)
        }
        Err(Errno::AGAIN) => Ok(false),
        Err(e) => Err(e.into()),
    }
}

pub fn read_clock() -> (Clock, Date) {
    let now = OffsetDateTime::now_local().unwrap_or_else(|_| OffsetDateTime::now_utc());
    (
        Clock {
            hour: now.hour(),
            minute: now.minute(),
        },
        Date {
            day: now.day(),
            month: u8::from(now.month()),
            year: (now.year() % 100) as u8,
        },
    )
}

pub fn read_battery() -> Battery {
    let percent: u8 = read_sysfs_num("/sys/class/power_supply/BAT0/capacity").unwrap_or(100);
    let state: u8 = read_sysfs_with("/sys/class/power_supply/BAT0/status", |s| {
        Some(match s {
            "Discharging" => 1,
            "Charging" => 2,
            "Full" => 3,
            _ => 0,
        })
    })
    .unwrap_or(0);

    let mut estimate_m = 0;
    if state == 1 || state == 2 {
        let current_now: u64 = read_sysfs_num("/sys/class/power_supply/BAT0/current_now")
            .or_else(|| read_sysfs_num("/sys/class/power_supply/BAT0/power_now"))
            .unwrap_or(0);

        if current_now > 0 {
            let charge_now: u64 = read_sysfs_num("/sys/class/power_supply/BAT0/charge_now")
                .or_else(|| read_sysfs_num("/sys/class/power_supply/BAT0/energy_now"))
                .unwrap_or(0);

            if state == 1 {
                estimate_m = ((charge_now as f64 / current_now as f64) * 60.0) as u16;
            } else {
                let charge_full: u64 = read_sysfs_num("/sys/class/power_supply/BAT0/charge_full")
                    .or_else(|| read_sysfs_num("/sys/class/power_supply/BAT0/energy_full"))
                    .unwrap_or(charge_now);
                if charge_full > charge_now {
                    estimate_m =
                        (((charge_full - charge_now) as f64 / current_now as f64) * 60.0) as u16;
                }
            }
        }
    }

    Battery {
        percent,
        state,
        estimate_m,
    }
}

fn read_sysfs_with<T>(path: &str, f: impl FnOnce(&str) -> Option<T>) -> Option<T> {
    let mut buf = [0u8; 24];
    let mut file = File::open(path).ok()?;
    let len = file.read(&mut buf).ok()?;
    f(std::str::from_utf8(&buf[..len]).ok()?.trim_end())
}

fn read_sysfs_num<T: std::str::FromStr>(path: &str) -> Option<T> {
    read_sysfs_with(path, |s| s.parse().ok())
}

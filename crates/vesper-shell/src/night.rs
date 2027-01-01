//! The warmer colors of the night, done by the compositor. While they follow the sun, it is looked at once a minute.

use std::time::Duration;

use chrono::Utc;
use gpui_kit::*;
use vesper_core::link::Request;
use vesper_core::night::{DAY, When};
use vesper_system::computer;

use crate::desktop::ask;
use crate::state::settings::Settings;

const EACH: Duration = Duration::from_secs(60);

struct Light {
    when: When,
    now: u16,
    following: Task<()>,
}

impl Global for Light {}

pub fn keep(cx: &mut App) {
    cx.set_global(Light {
        when: When::Never,
        now: DAY,
        following: Task::ready(()),
    });
    // A shell that ended may have left another one.
    ask(&Request::Warmth(DAY), cx);
    look(cx);
    cx.observe_global::<Settings>(look).detach();
}

fn look(cx: &mut App) {
    let when = cx.global::<Settings>().night;
    if std::mem::replace(&mut cx.global_mut::<Light>().when, when) == when {
        return;
    }
    let following = cx.spawn(async move |cx| {
        loop {
            let light = cx.background_executor().spawn(async move {
                let place = match when {
                    When::Sun => computer::place(),
                    When::Never | When::Always => Default::default(),
                };
                when.light(Utc::now(), place)
            });
            let light = light.await;
            cx.update(|cx| {
                if std::mem::replace(&mut cx.global_mut::<Light>().now, light) != light {
                    ask(&Request::Warmth(light), cx);
                }
            });
            if when != When::Sun {
                return;
            }
            cx.background_executor().timer(EACH).await;
        }
    });
    cx.global_mut::<Light>().following = following;
}

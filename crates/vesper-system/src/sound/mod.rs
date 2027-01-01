//! The volume and the outputs, from the sound server.

mod client;

use std::ffi::{CStr, CString};
use std::time::Duration;

use async_channel::{Receiver, Sender};
use async_io::Timer;
use pulseaudio::protocol::port_info::{PortAvailable, PortInfo, PortType};
use pulseaudio::protocol::{
    ChannelVolume, Command, GetSinkInfo, GetSourceInfo, Prop, Props, ProtocolError, ServerInfo,
    SetDeviceMuteParams, SetDeviceVolumeParams, SetPortParams, SetStreamMuteParams,
    SetStreamVolumeParams, SinkInfo, SinkInputInfo, SourceInfo, SubscriptionMask, Volume as Level,
};
use vesper_core::sound::{Application, Device, Kind, Output, Sound, Volume};

use crate::bus;
use client::{Client, name};

/// One change comes as several messages: they are read together.
const SETTLE: Duration = Duration::from_millis(40);
/// Between the attempts to reach a server that is not there, the first and the longest wait.
const RETRY: (Duration, Duration) = (Duration::from_secs(1), Duration::from_secs(60));

/// What has a volume.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Output(String),
    Input(String),
    /// All the sounds of an application.
    Application(Vec<u32>),
}

/// What can be asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    /// From 0 to 100.
    Volume(Target, u8),
    Mute(Target, bool),
    /// Another output: the card and its connector.
    Output(String, Option<String>),
    /// The same for the microphone.
    Input(String, Option<String>),
    /// How much of an output is at the right, from 0 to 100.
    Balance(String, u8),
}

/// Tells the state each time it changes and does what is asked, until one of both ends.
pub async fn run(requests: Receiver<Request>, states: Sender<Sound>) {
    let follow = async move {
        let mut wait = RETRY.0;
        while !states.is_closed() {
            let mut told = false;
            if let Err(error) = follow(&states, &mut told).await {
                log::debug!("the sound server is not there: {error}");
            }
            if told {
                wait = RETRY.0;
                let _ = states.send(Sound::default()).await;
            }
            Timer::after(wait).await;
            wait = (wait * 2).min(RETRY.1);
        }
        true
    };
    bus::until_one_ends(follow, answer(requests)).await;
}

/// Until the connection ends. `told` says whether it sent some state.
async fn follow(states: &Sender<Sound>, told: &mut bool) -> Result<(), ProtocolError> {
    let mut client = Client::connect().await?;
    let changes = SubscriptionMask::SINK
        | SubscriptionMask::SOURCE
        | SubscriptionMask::SINK_INPUT
        | SubscriptionMask::SERVER;
    client.order(&Command::Subscribe(changes)).await?;
    let mut last = None;
    loop {
        let server: ServerInfo = client.ask(&Command::GetServerInfo).await?;
        // What changed before this answer is in the next ones.
        client.changed = false;
        let sinks: Vec<SinkInfo> = client.ask(&Command::GetSinkInfoList).await?;
        let sources: Vec<SourceInfo> = client.ask(&Command::GetSourceInfoList).await?;
        let streams: Vec<SinkInputInfo> = client.ask(&Command::GetSinkInputInfoList).await?;
        let sound = sound(&server, &sinks, &sources, &streams);
        if last.as_ref() != Some(&sound) {
            if states.send(sound.clone()).await.is_err() {
                return Ok(());
            }
            *told = true;
            last = Some(sound);
        }
        client.change().await?;
        Timer::after(SETTLE).await;
    }
}

async fn answer(requests: Receiver<Request>) {
    let mut open: Option<Client> = None;
    while let Some(next) = bus::next_requests(&requests, replaces).await {
        for request in next {
            let mut client = match open.take() {
                Some(client) => client,
                None => match Client::connect().await {
                    Ok(client) => client,
                    Err(error) => {
                        log::warn!("no sound server: {error}");
                        continue;
                    }
                },
            };
            match ask(&mut client, &request).await {
                Ok(()) => open = Some(client),
                // The answers would no longer match: the next request connects again.
                Err(error) => log::warn!("could not do {request:?}: {error}"),
            }
        }
    }
}

fn replaces(new: &Request, old: &Request) -> bool {
    match (new, old) {
        (Request::Volume(new, _), Request::Volume(old, _))
        | (Request::Mute(new, _), Request::Mute(old, _)) => new == old,
        (Request::Output(..), Request::Output(..)) | (Request::Input(..), Request::Input(..)) => {
            true
        }
        (Request::Balance(new, _), Request::Balance(old, _)) => new == old,
        _ => false,
    }
}

async fn ask(client: &mut Client, request: &Request) -> Result<(), ProtocolError> {
    match request {
        Request::Volume(Target::Output(device), percent) => {
            let device_name = Some(name(device)?);
            let sink = GetSinkInfo {
                index: None,
                name: device_name.clone(),
            };
            let sink: SinkInfo = client.ask(&Command::GetSinkInfo(sink)).await?;
            let order = SetDeviceVolumeParams {
                device_index: None,
                device_name,
                volume: scaled(&sink.cvolume, *percent),
            };
            client.order(&Command::SetSinkVolume(order)).await
        }
        Request::Volume(Target::Input(device), percent) => {
            let device_name = Some(name(device)?);
            let source = GetSourceInfo {
                index: None,
                name: device_name.clone(),
            };
            let source: SourceInfo = client.ask(&Command::GetSourceInfo(source)).await?;
            let order = SetDeviceVolumeParams {
                device_index: None,
                device_name,
                volume: scaled(&source.cvolume, *percent),
            };
            client.order(&Command::SetSourceVolume(order)).await
        }
        Request::Volume(Target::Application(streams), percent) => {
            for index in streams.iter().copied() {
                let stream: SinkInputInfo = client.ask(&Command::GetSinkInputInfo(index)).await?;
                let volume = scaled(&stream.cvolume, *percent);
                let order = SetStreamVolumeParams { index, volume };
                client.order(&Command::SetSinkInputVolume(order)).await?;
            }
            Ok(())
        }
        Request::Mute(Target::Output(device), mute) => {
            let order = muted(device, *mute)?;
            client.order(&Command::SetSinkMute(order)).await
        }
        Request::Mute(Target::Input(device), mute) => {
            let order = muted(device, *mute)?;
            client.order(&Command::SetSourceMute(order)).await
        }
        Request::Mute(Target::Application(streams), mute) => {
            for index in streams.iter().copied() {
                let order = SetStreamMuteParams { index, mute: *mute };
                client.order(&Command::SetSinkInputMute(order)).await?;
            }
            Ok(())
        }
        Request::Output(device, port) => {
            if let Some(port) = port {
                let order = SetPortParams {
                    index: None,
                    name: Some(name(device)?),
                    port_name: name(port)?,
                };
                client.order(&Command::SetSinkPort(order)).await?;
            }
            client.order(&Command::SetDefaultSink(name(device)?)).await
        }
        Request::Input(device, port) => {
            if let Some(port) = port {
                let order = SetPortParams {
                    index: None,
                    name: Some(name(device)?),
                    port_name: name(port)?,
                };
                client.order(&Command::SetSourcePort(order)).await?;
            }
            let order = Command::SetDefaultSource(name(device)?);
            client.order(&order).await
        }
        Request::Balance(device, right) => {
            let device_name = Some(name(device)?);
            let sink = GetSinkInfo {
                index: None,
                name: device_name.clone(),
            };
            let sink: SinkInfo = client.ask(&Command::GetSinkInfo(sink)).await?;
            let order = SetDeviceVolumeParams {
                device_index: None,
                device_name,
                volume: balanced(&sink.cvolume, *right),
            };
            client.order(&Command::SetSinkVolume(order)).await
        }
    }
}

fn muted(device: &str, mute: bool) -> Result<SetDeviceMuteParams, ProtocolError> {
    Ok(SetDeviceMuteParams {
        device_index: None,
        device_name: Some(name(device)?),
        mute,
    })
}

/// The volume of the loudest channel.
fn percent(volume: &ChannelVolume) -> u8 {
    let loudest = volume.channels().iter().map(Level::as_u32).max();
    let percent = u64::from(loudest.unwrap_or_default()) * 100;
    let normal = u64::from(Level::NORM.as_u32());
    u8::try_from((percent + normal / 2) / normal).unwrap_or(u8::MAX)
}

/// The channels with the loudest at `percent` and the same balance between them.
fn scaled(volume: &ChannelVolume, percent: u8) -> ChannelVolume {
    let wanted = u64::from(Level::NORM.as_u32()) * u64::from(percent) / 100;
    let loudest = volume.channels().iter().map(Level::as_u32).max();
    let loudest = u64::from(loudest.unwrap_or_default());
    let mut scaled = ChannelVolume::empty();
    for channel in volume.channels() {
        let raw = (u64::from(channel.as_u32()) * wanted)
            .checked_div(loudest)
            .unwrap_or(wanted);
        scaled.push(Level::from_u32_clamped(
            u32::try_from(raw).unwrap_or(u32::MAX),
        ));
    }
    scaled
}

/// How much of two channels is at the right.
fn balance(volume: &ChannelVolume) -> Option<u8> {
    let [left, right] = volume.channels() else {
        return None;
    };
    let (left, right) = (f64::from(left.as_u32()), f64::from(right.as_u32()));
    let loudest = left.max(right);
    let middle = 50.0;
    let balance = match loudest > 0.0 {
        true => middle + middle * (right - left) / loudest,
        false => middle,
    };
    Some(balance.round() as u8)
}

/// Two channels with the loudest as it is.
fn balanced(volume: &ChannelVolume, right: u8) -> ChannelVolume {
    if volume.channels().len() != 2 {
        return *volume;
    }
    let loudest = volume.channels().iter().map(Level::as_u32).max();
    let loudest = f64::from(loudest.unwrap_or_default());
    let right = f64::from(right.min(100)) / 50.0;
    let mut balanced = ChannelVolume::empty();
    for part in [2.0 - right, right] {
        let raw = loudest * part.min(1.0);
        balanced.push(Level::from_u32_clamped(raw.round() as u32));
    }
    balanced
}

/// Each place of the microphones that has something plugged into it.
fn inputs(sources: &[SourceInfo], default: Option<u32>) -> Vec<Output> {
    let mut inputs = Vec::new();
    let real = sources.iter();
    for source in real.filter(|source| source.monitor_of_sink_index.is_none()) {
        let own = text(source.description.as_ref().unwrap_or(&source.name));
        let in_use = default == Some(source.index);
        let input = |port: Option<&PortInfo>, active| Output {
            device: text(&source.name),
            port: port.map(|port| text(&port.name)),
            name: match port.and_then(|port| port.description.as_ref()) {
                Some(port) => text(port),
                None => own.clone(),
            },
            kind: kind(port, &source.props),
            active: in_use && active,
        };
        if source.ports.is_empty() {
            inputs.push(input(None, true));
        }
        for (index, port) in source.ports.iter().enumerate() {
            let active = index == source.active_port;
            if port.available != PortAvailable::No || active {
                inputs.push(input(Some(port), active));
            }
        }
    }
    inputs
}

fn sound(
    server: &ServerInfo,
    sinks: &[SinkInfo],
    sources: &[SourceInfo],
    streams: &[SinkInputInfo],
) -> Sound {
    let sink = sinks
        .iter()
        .find(|sink| Some(&sink.name) == server.default_sink_name.as_ref());
    // What is heard is a source too, but nobody speaks to it.
    let source = sources.iter().find(|source| {
        Some(&source.name) == server.default_source_name.as_ref()
            && source.monitor_of_sink_index.is_none()
    });
    Sound {
        output: sink.map(|sink| device(&sink.name, &sink.cvolume, sink.muted)),
        outputs: outputs(sinks, sink.map(|sink| sink.index)),
        inputs: inputs(sources, source.map(|source| source.index)),
        input: source.map(|source| device(&source.name, &source.cvolume, source.muted)),
        applications: applications(streams),
    }
}

fn device(id: &CString, volume: &ChannelVolume, muted: bool) -> Device {
    Device {
        id: text(id),
        volume: Volume {
            percent: percent(volume),
            muted,
        },
        balance: balance(volume),
    }
}

/// Each connector that has something plugged into it.
fn outputs(sinks: &[SinkInfo], default: Option<u32>) -> Vec<Output> {
    let mut outputs: Vec<Output> = Vec::new();
    for sink in sinks {
        let own = sink.description.as_ref().unwrap_or(&sink.name);
        let in_use = default == Some(sink.index);
        if sink.ports.is_empty() {
            outputs.push(Output {
                device: text(&sink.name),
                port: None,
                name: text(own),
                kind: kind(None, &sink.props),
                active: in_use,
            });
        }
        // The card of the computer has a name that says nothing: its connectors say more.
        let internal = property(&sink.props, Prop::DeviceFormFactor).as_deref() == Some("internal")
            || property(&sink.props, Prop::DeviceBus).as_deref() == Some("pci");
        for (index, port) in sink.ports.iter().enumerate() {
            let active = index == sink.active_port;
            if port.available == PortAvailable::No && !active {
                continue;
            }
            let connector = port.description.as_ref().filter(|_| internal);
            outputs.push(Output {
                device: text(&sink.name),
                port: Some(text(&port.name)),
                name: text(connector.unwrap_or(own)),
                kind: kind(Some(port), &sink.props),
                active: in_use && active,
            });
        }
    }
    outputs
}

fn kind(port: Option<&PortInfo>, props: &Props) -> Kind {
    match port.map(|port| port.port_type) {
        Some(PortType::Speaker) => return Kind::Speakers,
        Some(PortType::Headphones | PortType::Headset) => return Kind::Headphones,
        Some(PortType::Hdmi | PortType::Tv | PortType::Video) => return Kind::Screen,
        _ => {}
    }
    match property(props, Prop::DeviceFormFactor).as_deref() {
        Some("headphone" | "headset" | "hands-free") => Kind::Headphones,
        Some("speaker" | "internal" | "portable" | "hifi") => Kind::Speakers,
        Some("tv") => Kind::Screen,
        _ => Kind::Other,
    }
}

/// The sounds of the same application together, without the ones of the notices.
fn applications(streams: &[SinkInputInfo]) -> Vec<Application> {
    let mut applications: Vec<Application> = Vec::new();
    for stream in streams {
        let settable = stream.has_volume && stream.volume_writable;
        if !settable || property(&stream.props, Prop::MediaRole).as_deref() == Some("event") {
            continue;
        }
        let name = property(&stream.props, Prop::ApplicationName);
        let name = name.unwrap_or_else(|| text(&stream.name));
        let volume = Volume {
            percent: percent(&stream.cvolume),
            muted: stream.muted,
        };
        match applications.iter_mut().find(|known| known.name == name) {
            Some(known) => {
                known.streams.push(stream.index);
                known.volume.percent = known.volume.percent.max(volume.percent);
                known.volume.muted &= volume.muted;
            }
            None => applications.push(Application {
                streams: vec![stream.index],
                name,
                program: property(&stream.props, Prop::ApplicationProcessBinary),
                volume,
            }),
        }
    }
    applications
}

fn text(text: &CStr) -> String {
    text.to_string_lossy().into_owned()
}

fn property(props: &Props, name: Prop) -> Option<String> {
    let value = props.get(name)?;
    let value = value.strip_suffix(&[0]).unwrap_or(value);
    let value = String::from_utf8_lossy(value).into_owned();
    (!value.is_empty()).then_some(value)
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;
    use pulseaudio::protocol::port_info::PortDirection;

    use super::*;

    fn channels(raw: &[u32]) -> ChannelVolume {
        let mut volume = ChannelVolume::empty();
        for raw in raw {
            volume.push(Level::from_u32_clamped(*raw));
        }
        volume
    }

    fn port(name: &CStr, port_type: PortType, available: PortAvailable) -> PortInfo {
        PortInfo {
            name: name.to_owned(),
            port_type,
            description: Some(name.to_owned()),
            dir: PortDirection::Input,
            priority: 0,
            available,
            availability_group: None,
        }
    }

    #[test]
    fn the_balance_stays() {
        let normal = Level::NORM.as_u32();
        let volume = channels(&[normal, normal / 2]);
        assert_eq!(percent(&volume), 100);
        let quiet = scaled(&volume, 50);
        assert_eq!(quiet, channels(&[normal / 2, normal / 4]));
        assert_eq!(percent(&quiet), 50);
        // From silence there is no balance to keep.
        assert_eq!(scaled(&channels(&[0, 0]), 100), channels(&[normal, normal]));
        for asked in 0..=100 {
            assert_eq!(percent(&scaled(&volume, asked)), asked);
        }
    }

    #[test]
    fn the_loudest_channel_stays_when_the_balance_changes() {
        let normal = Level::NORM.as_u32();
        let volume = channels(&[normal, normal]);
        assert_eq!(balance(&volume), Some(50));
        assert_eq!(balance(&channels(&[normal])), None);
        for right in [0, 20, 50, 80, 100] {
            let moved = balanced(&volume, right);
            assert_eq!((balance(&moved), percent(&moved)), (Some(right), 100));
        }
    }

    #[test]
    fn only_what_is_plugged_in_is_an_output() {
        let mut props = Props::new();
        props.set(Prop::DeviceFormFactor, c"internal");
        let sink = SinkInfo {
            index: 4,
            name: c"card".to_owned(),
            description: Some(c"Internal Audio".to_owned()),
            props,
            ports: vec![
                port(c"Speakers", PortType::Speaker, PortAvailable::Unknown),
                port(c"Headphones", PortType::Headphones, PortAvailable::No),
            ],
            ..SinkInfo::default()
        };
        let headset = SinkInfo {
            index: 5,
            name: c"usb".to_owned(),
            description: Some(c"USB Headset".to_owned()),
            ports: vec![port(c"Analog", PortType::Analog, PortAvailable::Unknown)],
            ..SinkInfo::default()
        };
        let found: Vec<_> = outputs(&[sink, headset], Some(5))
            .into_iter()
            .map(|output| (output.name, output.kind, output.active))
            .collect();
        let expected = [
            ("Speakers".to_string(), Kind::Speakers, false),
            ("USB Headset".to_string(), Kind::Other, true),
        ];
        assert_eq!(found, expected);
    }

    #[test]
    fn the_sounds_of_an_application_are_together() {
        let stream = |index, name: &CStr, role: &CStr, percent| {
            let mut props = Props::new();
            props.set(Prop::ApplicationName, name);
            props.set(Prop::MediaRole, role);
            SinkInputInfo {
                index,
                props,
                cvolume: scaled(&channels(&[1]), percent),
                has_volume: true,
                volume_writable: true,
                ..SinkInputInfo::default()
            }
        };
        let streams = [
            stream(1, c"Browser", c"video", 40),
            stream(2, c"Notices", c"event", 100),
            stream(3, c"Browser", c"music", 70),
        ];
        let found = applications(&streams);
        assert_eq!(found.len(), 1);
        assert_eq!(
            (found[0].name.as_str(), found[0].volume.percent),
            ("Browser", 70)
        );
        assert_eq!(found[0].streams, [1, 3]);
    }

    #[test]
    fn a_computer_without_sound_has_nothing() {
        assert_eq!(
            sound(&ServerInfo::default(), &[], &[], &[]),
            Sound::default()
        );
    }
}

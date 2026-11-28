//! The media session between a host and a client.

#[cfg(test)]
mod spike {
    use std::{
        collections::VecDeque,
        net::SocketAddr,
        sync::Arc,
        time::{Duration, Instant},
    };
    use str0m::{
        Candidate, Event, Input, Output, Rtc,
        change::SdpOffer,
        format::Codec,
        media::{Direction, MediaKind, Mid},
        net::{Protocol, Receive},
    };

    struct Peer {
        rtc: Rtc,
        addr: SocketAddr,
        events: Vec<Event>,
    }

    fn peer(addr: &str, now: Instant) -> Peer {
        let mut rtc = Rtc::builder()
            .set_crypto_provider(Arc::new(str0m::crypto::from_feature_flags()))
            .clear_codecs()
            .enable_h264(true)
            .build(now);
        let addr: SocketAddr = addr.parse().unwrap();
        rtc.add_local_candidate(Candidate::host(addr, "udp").unwrap());
        Peer {
            rtc,
            addr,
            events: vec![],
        }
    }

    fn drain(p: &mut Peer, out: &mut VecDeque<(SocketAddr, SocketAddr, Vec<u8>)>) -> Instant {
        loop {
            match p.rtc.poll_output().unwrap() {
                Output::Timeout(t) => return t,
                Output::Transmit(t) => {
                    out.push_back((t.source, t.destination, t.contents.to_vec()))
                }
                Output::Event(e) => p.events.push(e),
            }
        }
    }

    #[test]
    fn two_instances_exchange_video_and_data() {
        let start = Instant::now();
        let mut host = peer("10.0.0.1:5000", start);
        let mut client = peer("10.0.0.2:6000", start);

        let mut change = host.rtc.sdp_api();
        let mid: Mid = change.add_media(MediaKind::Video, Direction::SendOnly, None, None, None);
        let channel = change.add_channel("remote.v1".into());
        let (offer, pending) = change.apply().unwrap();
        // The offer travels as text, as it does over the signaling channel.
        let offer = SdpOffer::from_sdp_string(&offer.to_sdp_string()).unwrap();
        let answer = client.rtc.sdp_api().accept_offer(offer).unwrap();
        host.rtc.sdp_api().accept_answer(pending, answer).unwrap();

        let mut now = start;
        let mut wire = VecDeque::new();
        let mut sent = 0u8;
        let mut received_frames = vec![];
        let mut received_data = vec![];
        for _ in 0..4000 {
            let a = drain(&mut host, &mut wire);
            let b = drain(&mut client, &mut wire);
            while let Some((source, destination, contents)) = wire.pop_front() {
                let to = if destination == host.addr {
                    &mut host
                } else {
                    &mut client
                };
                let input = Input::Receive(
                    now,
                    Receive {
                        proto: Protocol::Udp,
                        source,
                        destination,
                        contents: contents.as_slice().try_into().unwrap(),
                    },
                );
                to.rtc.handle_input(input).unwrap();
                drain(to, &mut wire);
            }
            if host.rtc.is_connected() && sent < 30 && now >= start + Duration::from_millis(200) {
                let pt = host
                    .rtc
                    .codec_config()
                    .find(|p| p.spec().codec == Codec::H264)
                    .unwrap()
                    .pt();
                // An IDR slice NAL unit in Annex B form carrying a counter.
                let frame = vec![0, 0, 0, 1, 0x65, 0x88, sent, 0x42, 0x42];
                let rtp = str0m::media::MediaTime::from_90khz(sent as u64 * 1500);
                host.rtc
                    .writer(mid)
                    .unwrap()
                    .write(pt, now, rtp, frame)
                    .unwrap();
                drain(&mut host, &mut wire);
                if let Some(mut c) = host.rtc.channel(channel) {
                    c.write(true, &[sent]).unwrap();
                    drain(&mut host, &mut wire);
                }
                sent += 1;
            }
            for e in client.events.drain(..) {
                match e {
                    Event::MediaData(d) => received_frames.push(d.data.to_vec()),
                    Event::ChannelData(d) => received_data.push(d.data),
                    _ => {}
                }
            }
            if received_frames.len() >= 25 && received_data.len() >= 25 {
                break;
            }
            now = a
                .min(b)
                .max(now + Duration::from_millis(1))
                .min(now + Duration::from_millis(20));
            host.rtc.handle_input(Input::Timeout(now)).unwrap();
            client.rtc.handle_input(Input::Timeout(now)).unwrap();
        }
        assert!(
            received_frames.len() >= 25,
            "frames: {}",
            received_frames.len()
        );
        assert!(received_data.len() >= 25, "data: {}", received_data.len());
        assert!(
            received_frames[0].ends_with(&[0x65, 0x88, 0, 0x42, 0x42]),
            "{:?}",
            received_frames[0]
        );
    }
}

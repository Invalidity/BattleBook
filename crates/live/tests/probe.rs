use battlebook_live::clean::clean;
use battlebook_live::packet::{self, TCP_SYN, build_ipv4_frame, linktype};
use battlebook_live::pcapfile::{self, Record};
use battlebook_live::report;
use battlebook_live::session::{Direction, Session, Verdict};
use battlebook_live::stream::HalfStream;
use battlebook_live::tls::{self, Hello};
use std::collections::HashSet;
use std::net::{IpAddr, SocketAddr};

const PC: &str = "192.168.1.20:51000";
const GAME: &str = "203.0.113.7:5588";

fn addr(s: &str) -> SocketAddr {
    s.parse().unwrap()
}

fn local() -> HashSet<IpAddr> {
    [addr(PC).ip()].into_iter().collect()
}

#[test]
fn reads_a_tcp_payload_from_an_ethernet_frame() {
    let mut frame = build_ipv4_frame(addr(PC), addr(GAME), 1000, 0, b"%xt%zm%hi%\0");
    // Ethernet pads short frames; the IP length must win.
    frame.extend_from_slice(&[0; 6]);
    let seg = packet::parse(linktype::ETHERNET, &frame).expect("a TCP segment");
    assert_eq!(seg.src, addr(PC));
    assert_eq!(seg.dst, addr(GAME));
    assert_eq!(seg.seq, 1000);
    assert_eq!(seg.payload, b"%xt%zm%hi%\0");
}

#[test]
fn skips_retransmits_and_splits_on_null_bytes() {
    let mut half = HalfStream::default();
    half.syn(99);
    let first = half.push(100, b"%xt%a%\0%xt%b");
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].bytes, b"%xt%a%");
    // The same segment again adds nothing.
    assert!(half.push(100, b"%xt%a%\0%xt%b").is_empty());
    let second = half.push(112, b"%\0");
    assert_eq!(second[0].bytes, b"%xt%b%");
    assert_eq!(half.gaps, 0);
}

#[test]
fn a_gap_drops_the_broken_message() {
    let mut half = HalfStream::default();
    assert!(half.push(1, b"%xt%start").is_empty());
    let after_gap = half.push(50, b"tail%\0%xt%next%\0");
    assert_eq!(half.gaps, 1);
    assert_eq!(after_gap.len(), 2);
    assert_eq!(after_gap[0].bytes, b"tail%");
}

fn fight(session: &mut Session) {
    let mut out_seq = 10;
    let mut in_seq = 5000;
    let mut add = |session: &mut Session, at: f64, out: bool, text: &str| {
        let (src, dst, seq) = if out {
            (PC, GAME, &mut out_seq)
        } else {
            (GAME, PC, &mut in_seq)
        };
        let mut payload = text.as_bytes().to_vec();
        payload.push(0);
        let frame = build_ipv4_frame(addr(src), addr(dst), *seq, 0, &payload);
        *seq += payload.len() as u32;
        session.add_frame(at, linktype::ETHERNET, &frame);
    };
    add(session, 100.5, true, "%xt%zm%moveToCell%1%Enter%Spawn%");
    add(
        session,
        101.0,
        false,
        r#"{"t":"xt","b":{"r":-1,"o":{"cmd":"ct","m":{"1":{"intHP":15555555}},"p":{"TestHero":{"intHP":3000}}}}}"#,
    );
    add(
        session,
        101.5,
        false,
        r#"{"t":"xt","b":{"r":-1,"o":{"cmd":"uotls","unm":"TestHero","uoName":"testhero","strEmail":"k@example.com"}}}"#,
    );
    add(
        session,
        102.0,
        false,
        "%xt%chatm%-1%zone~hello from TestHero%testhero%",
    );
    add(
        session,
        102.5,
        false,
        "%xt%loginResponse%-1%true%TestHero%abcdef0123456789abcdef0123456789%",
    );
    add(
        session,
        103.0,
        false,
        "%xt%server%-1%Joined 203.0.113.7 as TestHero and Test-Ally%",
    );
}

#[test]
fn finds_the_game_connection_and_its_messages() {
    let mut session = Session::new(100.0, local());
    session.add_frame(
        100.1,
        linktype::ETHERNET,
        &build_ipv4_frame(addr(PC), addr(GAME), 9, TCP_SYN, b""),
    );
    fight(&mut session);
    assert_eq!(session.verdict(), Verdict::PlainText { port: 5588 });
    assert_eq!(session.messages.len(), 6);
    assert_eq!(session.messages[0].direction, Direction::Out);
    assert_eq!(session.messages[1].direction, Direction::In);
    assert!((session.messages[0].at - 0.5).abs() < 1e-9);
}

#[test]
fn a_busy_unreadable_connection_reads_as_encrypted() {
    let mut session = Session::new(0.0, local());
    let mut seq = 1;
    for i in 0..25u8 {
        let payload: Vec<u8> = (0..64)
            .map(|n: u8| n.wrapping_mul(37).wrapping_add(i) | 0x80)
            .collect();
        let frame = build_ipv4_frame(addr(GAME), addr(PC), seq, 0, &payload);
        seq += payload.len() as u32;
        session.add_frame(f64::from(i), linktype::ETHERNET, &frame);
    }
    assert_eq!(session.verdict(), Verdict::LooksEncrypted { port: 5588 });
    assert!(session.messages.is_empty());
}

#[test]
fn https_alone_leaves_the_verdict_waiting() {
    let mut session = Session::new(0.0, local());
    let web = addr("198.51.100.1:443");
    let mut seq = 1;
    for i in 0..30u8 {
        let payload = vec![0x80 | i; 100];
        session.add_frame(
            f64::from(i),
            linktype::ETHERNET,
            &build_ipv4_frame(web, addr(PC), seq, 0, &payload),
        );
        seq += 100;
    }
    assert_eq!(session.verdict(), Verdict::Waiting);
}

#[test]
fn cleaning_removes_logins_chat_and_names() {
    let mut session = Session::new(100.0, local());
    fight(&mut session);
    let cleaned = clean(&session.messages, &["Test-Ally".to_string()]);
    assert_eq!(cleaned.dropped.get("login"), Some(&1));
    assert_eq!(cleaned.dropped.get("chat"), Some(&1));
    let all: String = cleaned
        .messages
        .iter()
        .map(|m| m.text.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    for secret in [
        "TestHero",
        "testhero",
        "Test-Ally",
        "k@example.com",
        "203.0.113.7",
        "abcdef0123456789",
    ] {
        assert!(!all.contains(secret), "{secret} survived cleaning:\n{all}");
    }
    assert!(all.contains("player1"), "{all}");
    assert!(all.contains("player2"), "{all}");
    assert!(all.contains("15555555"), "boss HP should stay: {all}");
    assert!(all.contains("[ip hidden]"), "{all}");
    assert_eq!(cleaned.names, 2);
}

#[test]
fn players_seen_only_in_combat_updates_are_swapped() {
    // Nobody here joins the room or shows in the who list: their names only
    // come as `p` keys and a monster's `targets`.
    let all = cleaned_text(&[
        r#"{"t":"xt","b":{"r":-1,"o":{"cmd":"cb","m":{"1":{"intState":2}},"p":{"Mossgrave":{}}}}}"#,
        r#"{"t":"xt","b":{"r":-1,"o":{"cmd":"ct","m":{"1":{"intHP":0,"targets":["Mossgrave","quiet fern"]}},"p":{"Mossgrave":{"intHP":5200,"intMP":100},"quiet fern":{"intHP":3100}}}}}"#,
        r#"{"t":"xt","b":{"r":-1,"o":{"cmd":"umsg","s":"quiet fern is protected from massive damage!"}}}"#,
    ]);
    for name in ["Mossgrave", "quiet fern"] {
        assert!(!all.contains(name), "{name} survived cleaning:\n{all}");
    }
    assert!(all.contains(r#""p":{"player1":{}}"#), "{all}");
    assert!(all.contains("player2 is protected"), "{all}");
    // Monster numbers and stats stay.
    assert!(all.contains(r#""intHP":5200"#), "{all}");
}

#[test]
fn the_log_holds_marks_and_no_raw_details() {
    let mut session = Session::new(100.0, local());
    fight(&mut session);
    session.mark(102.2);
    let cleaned = clean(&session.messages, &[]);
    let log = report::render(&session, &cleaned, "2026-12-14 06:30 UTC");
    assert!(log.contains("Plain text: game messages are readable (server port 5588)."));
    assert!(log.contains("never sent, changed or blocked"));
    assert!(log.contains("---- mark 1 ----"));
    assert!(log.contains("server port  5588"));
    assert!(!log.contains("192.168.1.20"));
    assert!(!log.contains("TestHero"));
    let mark_line = log.find("---- mark 1 ----").unwrap();
    let later = log.find("3.000s  in").unwrap();
    assert!(mark_line < later, "marks sit in time order:\n{log}");
}

#[test]
fn a_saved_capture_file_goes_through_the_same_steps() {
    let records = vec![
        Record {
            at: 50.25,
            frame: build_ipv4_frame(addr(PC), addr(GAME), 1, 0, b"%xt%zm%hello%\0"),
        },
        Record {
            at: 50.75,
            frame: build_ipv4_frame(addr(GAME), addr(PC), 7, 0, b"%xt%ct%-1%\0"),
        },
    ];
    let bytes = pcapfile::write(linktype::ETHERNET, &records);
    let file = pcapfile::read(&bytes).expect("reads back");
    assert_eq!(file.linktype, linktype::ETHERNET);
    assert_eq!(file.records.len(), 2);
    assert!((file.records[0].at - 50.25).abs() < 1e-6);

    let mut session = Session::new(file.records[0].at, local());
    for r in &file.records {
        session.add_frame(r.at, file.linktype, &r.frame);
    }
    assert_eq!(session.verdict(), Verdict::PlainText { port: 5588 });
    assert_eq!(session.messages.len(), 2);
}

/// A TLS ClientHello naming `host`, with a large extension before the
/// server name, as real hellos with post-quantum key shares have.
fn client_hello(host: &str) -> Vec<u8> {
    let name = host.as_bytes();
    let mut server_name = ((name.len() + 3) as u16).to_be_bytes().to_vec();
    server_name.push(0);
    server_name.extend_from_slice(&(name.len() as u16).to_be_bytes());
    server_name.extend_from_slice(name);
    let mut extensions = vec![0x00, 0x15];
    extensions.extend_from_slice(&1200u16.to_be_bytes());
    extensions.extend(vec![0; 1200]);
    extensions.extend_from_slice(&[0x00, 0x00]);
    extensions.extend_from_slice(&(server_name.len() as u16).to_be_bytes());
    extensions.extend(server_name);
    let mut body = vec![3, 3];
    body.extend([7; 32]);
    body.push(0);
    body.extend_from_slice(&[0, 2, 0x13, 0x01, 1, 0]);
    body.extend_from_slice(&(extensions.len() as u16).to_be_bytes());
    body.extend(extensions);
    let mut handshake = vec![1];
    handshake.extend_from_slice(&(body.len() as u32).to_be_bytes()[1..]);
    handshake.extend(body);
    let mut record = vec![0x16, 3, 1];
    record.extend_from_slice(&(handshake.len() as u16).to_be_bytes());
    record.extend(handshake);
    record
}

/// A TLS connection to `server`: a ClientHello for `host` split over two
/// packets, then 30 packets of encrypted-looking replies.
fn tls_connection(session: &mut Session, server: &str, host: &str) {
    let hello = client_hello(host);
    let (first, second) = hello.split_at(700);
    let pc = addr("192.168.1.20:52000");
    session.add_frame(
        1.0,
        linktype::ETHERNET,
        &build_ipv4_frame(pc, addr(server), 1, 0, first),
    );
    session.add_frame(
        1.1,
        linktype::ETHERNET,
        &build_ipv4_frame(pc, addr(server), 701, 0, second),
    );
    let mut seq = 1;
    for i in 0..30u8 {
        let payload = vec![0x80 | i; 100];
        session.add_frame(
            2.0 + f64::from(i),
            linktype::ETHERNET,
            &build_ipv4_frame(addr(server), pc, seq, 0, &payload),
        );
        seq += 100;
    }
}

#[test]
fn tls_server_name_waits_for_the_whole_hello() {
    let hello = client_hello("ws8.aq.com");
    assert_eq!(tls::server_name(&hello), Hello::Host("ws8.aq.com".into()));
    assert_eq!(tls::server_name(&hello[..700]), Hello::NeedMore);
    assert_eq!(tls::server_name(b"%xt%zm%hi%"), Hello::NotTls);
}

#[test]
fn an_aqw_websocket_server_reads_as_encrypted_game_traffic() {
    let mut session = Session::new(0.0, local());
    tls_connection(&mut session, "104.18.9.46:443", "ws8.aq.com");
    assert_eq!(
        session.verdict(),
        Verdict::EncryptedGame {
            host: "ws8.aq.com".into(),
            port: 443
        }
    );
    let log = report::render(&session, &clean(&session.messages, &[]), "now");
    assert!(log.contains("Result: Encrypted: AQW's game connection goes to ws8.aq.com"));
    assert!(log.contains("readable  -  ws8.aq.com"), "{log}");
}

#[test]
fn other_sites_names_are_never_kept() {
    let mut session = Session::new(0.0, local());
    tls_connection(&mut session, "198.51.100.1:443", "example.org");
    tls_connection(&mut session, "198.51.100.2:443", "fakeaq.com");
    tls_connection(&mut session, "198.51.100.3:443", "game.aq.com");
    let hosts: Vec<_> = session
        .connections()
        .iter()
        .filter_map(|c| c.host())
        .collect();
    assert_eq!(hosts, ["game.aq.com"]);
    // game.aq.com serves the game files, not the game socket.
    assert_eq!(session.verdict(), Verdict::Waiting);
    let log = report::render(&session, &clean(&session.messages, &[]), "now");
    assert!(!log.contains("example.org"));
    assert!(!log.contains("fakeaq.com"));
}

#[test]
fn pcapng_files_get_a_clear_message() {
    let err = pcapfile::read(&[0x0a, 0x0d, 0x0d, 0x0a, 0, 0, 0, 0]).unwrap_err();
    assert!(err.contains("pcapng"));
}

fn incoming(text: &str) -> battlebook_live::session::Message {
    battlebook_live::session::Message {
        at: 0.0,
        direction: Direction::In,
        text: text.to_string(),
        terminated: true,
    }
}

fn cleaned_text(texts: &[&str]) -> String {
    let messages: Vec<_> = texts.iter().map(|t| incoming(t)).collect();
    clean(&messages, &[])
        .messages
        .iter()
        .map(|m| m.text.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

const TOKEN: &str = "Zx81kQ0pLm3vR7tY2wB9nC4d";

#[test]
fn json_keeps_game_data_and_hides_secrets() {
    let all = cleaned_text(&[
        r#"{"t":"xt","b":{"r":-1,"o":{"cmd":"initUserData","uid":271281,"data":{"strUsername":"TestHero","strHairFilename":"hair/M/SuggestedHair.swf","guild":{"Name":"Test Guild"},"guildRank":"Member","CharID":90000002}}}}"#,
        r#"{"t":"xt","b":{"r":-1,"o":{"cmd":"uotls","unm":"TestHero","o":{"uoName":"TestHero","ID":90000002,"entType":"p","entID":271281}}}}"#,
        r#"{"t":"xt","b":{"r":-1,"o":{"cmd":"equipItem","uid":271281,"ItemID":42573,"sMeta":"cp:1.30,gold:1.30,Undead:1.40","sFile":"items/pets/AkumiDrone2018Quest.swf","sLink":"AkumiDrone2018Quest","sType":"Pet"}}}"#,
        r#"{"t":"xt","b":{"r":-1,"o":{"cmd":"updateClass","uid":271281,"sClassName":"Legion Revenant"}}}"#,
        r#"{"t":"xt","b":{"r":-1,"o":{"cmd":"ct","a":[{"tInf":"p:271281","cInf":"m:1"}]}}}"#,
        &format!(
            r#"{{"t":"xt","b":{{"r":-1,"o":{{"cmd":"ping","ip":"203.0.113.9","acctid":555,"pwd":"hunter2","sKey":"{TOKEN}","note":"from 198.51.100.4"}}}}}}"#
        ),
    ]);
    for kept in [
        "271281",
        "90000002",
        r#""Name":"Test Guild""#,
        r#""guildRank":"Member""#,
        "hair/M/SuggestedHair.swf",
        "42573",
        "cp:1.30,gold:1.30,Undead:1.40",
        "items/pets/AkumiDrone2018Quest.swf",
        r#""sLink":"AkumiDrone2018Quest""#,
        "Legion Revenant",
        "p:271281",
    ] {
        assert!(all.contains(kept), "{kept} should stay:\n{all}");
    }
    for secret in [
        "TestHero",
        "203.0.113.9",
        "198.51.100.4",
        "555",
        "hunter2",
        TOKEN,
    ] {
        assert!(!all.contains(secret), "{secret} survived cleaning:\n{all}");
    }
    assert!(all.contains(r#""uoName":"player1""#), "{all}");
}

#[test]
fn xt_strings_keep_ids_and_hide_secrets() {
    let all = cleaned_text(&[
        r#"{"t":"xt","b":{"r":-1,"o":{"cmd":"uotls","unm":"TestHero"}}}"#,
        "%xt%exitArea%-1%100042%TestHero%",
        "%xt%zm%retrieveUserData%185%271281%",
        "%xt%zm%gar%1%0%a1>p:198090,a1>p:198180%wvz%",
        "%xt%uotls%-1%TestHero%tx:239,ty:327,sp:8,strFrame:Enter%",
        &format!("%xt%zm%ping%1%{TOKEN}%203.0.113.9%"),
    ]);
    for kept in [
        "%xt%exitArea%-1%100042%player1%",
        "%xt%zm%retrieveUserData%185%271281%",
        "%xt%zm%gar%1%0%a1>p:198090,a1>p:198180%wvz%",
        "%xt%uotls%-1%player1%tx:239,ty:327,sp:8,strFrame:Enter%",
        "%xt%zm%ping%1%[hidden]%[ip hidden]%",
    ] {
        assert!(all.contains(kept), "{kept} should be in:\n{all}");
    }
    assert!(!all.contains(TOKEN), "{all}");
}

#[test]
fn every_mark_press_is_numbered_and_logged() {
    let mut session = Session::new(100.0, local());
    session.mark(100.352);
    fight(&mut session);
    assert_eq!(session.mark(102.2), 2);
    // A press after the last message, like one just before Stop and save.
    assert_eq!(session.mark(160.9), 3);
    let cleaned = clean(&session.messages, &[]);
    let log = report::render(&session, &cleaned, "2026-12-15 15:50 UTC");
    for line in [
        "    0.352s  mark 1",
        "    2.200s  mark 2",
        "   60.900s  mark 3",
        "---- mark 1 ----",
        "---- mark 2 ----",
        "---- mark 3 ----",
    ] {
        assert!(log.contains(line), "{line} missing:\n{log}");
    }
}

#[test]
fn names_only_seen_in_xt_strings_are_swapped() {
    let all = cleaned_text(&[
        "%xt%uotls%-1%testbystander%tx:239,ty:327,sp:8,strFrame:Enter%",
        "%xt%exitArea%-1%100042%testtaunter%",
        r#"{"t":"xt","b":{"r":-1,"o":{"cmd":"ct","p":{"testbystander":{"intHP":2200}},"a":[{"tInf":"p:100042"}]}}}"#,
    ]);
    for name in ["testbystander", "testtaunter"] {
        assert!(!all.contains(name), "{name} survived cleaning:\n{all}");
    }
    for kept in [
        "%xt%uotls%-1%player1%tx:239,ty:327,sp:8,strFrame:Enter%",
        "%xt%exitArea%-1%100042%player2%",
        r#""p":{"player1":{"intHP":2200}}"#,
        "p:100042",
    ] {
        assert!(all.contains(kept), "{kept} should be in:\n{all}");
    }
}

#[test]
fn outgoing_zone_chat_is_dropped() {
    let messages: Vec<_> = [
        "%xt%zm%message%223246%see you at the boss%zone%",
        "%xt%zm%resPlayerTimed%223246%76665%",
    ]
    .iter()
    .map(|t| incoming(t))
    .collect();
    let cleaned = clean(&messages, &[]);
    assert_eq!(cleaned.dropped.get("chat"), Some(&1));
    assert_eq!(cleaned.messages.len(), 1);
    assert!(cleaned.messages[0].text.contains("resPlayerTimed"));
}

#[test]
fn names_in_the_who_list_are_swapped_but_quest_names_stay() {
    let all = cleaned_text(&[
        r#"{"t":"xt","b":{"r":-1,"o":{"cmd":"who","users":{"272474":{"ID":90000001,"sName":"quietfarmer","sClass":"Void Highlord","iLvl":100}}}}}"#,
        r#"{"t":"xt","b":{"r":-1,"o":{"cmd":"ccqr","bSuccess":1,"QuestID":9803,"sName":"Asterism's Toll"}}}"#,
    ]);
    assert!(!all.contains("quietfarmer"), "{all}");
    assert!(all.contains(r#""sName":"player1""#), "{all}");
    assert!(all.contains("90000001"), "{all}");
    assert!(all.contains("Void Highlord"), "{all}");
    assert!(all.contains(r#""sName":"Asterism's Toll""#), "{all}");
}

#[test]
fn a_message_that_is_one_long_code_is_described_not_shown() {
    let code = "eJyrVkrLz1eyUkpKLFKqBQAdegQ0+aB/c3Rv=";
    let all = cleaned_text(&[code, &format!("%xt%zm%ping%1%{TOKEN}%")]);
    assert!(!all.contains(code), "{all}");
    assert!(
        all.contains(&format!(
            // Its format bytes may follow, since it's the 4k+1 shape the
            // decoder trims.
            "[hidden message: {} chars of A-Z a-z 0-9 + / =",
            code.len()
        )),
        "{all}"
    );
    assert!(all.contains("%xt%zm%ping%1%[hidden]%"), "{all}");
}

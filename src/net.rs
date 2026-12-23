//! Online play for up to 8: one machine hosts, the others join it over TCP.
//! Standard library only.
//!
//!   cargo run                          solo (you + 7 bots)
//!   cargo run -- host [TAG] [PORT]     others join you; bots fill empty slots
//!   cargo run -- join ADDRESS [TAG]    ADDRESS is host or host:port
//!
//! The host owns the game: paint, supplies, fame, heat, bots and the order
//! of layers. A client moves its own writer (the host rejects impossible
//! jumps) and only ever ASKS to paint. Approved paints are sent to everyone
//! in order, and each machine runs the same spawn_graffiti() on them, so
//! walls match without sending any images. A late joiner is sent the whole
//! paint history first.
//!
//! No encryption and no password: only share the address with friends.

use crate::missions::StoryState;
use crate::types::*;
use bevy::prelude::*;
use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{channel, sync_channel, Receiver, SyncSender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const DEFAULT_PORT: u16 = 7777;
/// Bump whenever the protocol, the city or the paint rules change.
const VERSION: u16 = 1;
const MAGIC: u32 = 0x414C_4C43; // "ALLC"
const MAX_FRAME: usize = 1024;
/// Long enough to cover a joiner's window opening for the first time.
const SILENCE: Duration = Duration::from_secs(45);

// ------------------------------------------------------------- messages

#[derive(Clone, Debug, PartialEq)]
pub struct PlayerInfo {
    pub id: u8,
    pub human: bool,
    pub name: String,
    pub tag: String,
    pub pos: [f32; 3],
    pub yaw: f32,
    pub fame: i32,
    pub respect: i32,
    pub money: i32,
    pub cans: i32,
    pub posters: i32,
    pub stickers: i32,
    pub heat: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Msg {
    // client -> host
    Hello { tag: String },
    State { pos: [f32; 3], yaw: f32 },
    PaintRequest { wall_id: u32, kind: GraffitiKind, uv: [f32; 2] },
    Buy { paste: bool },
    // host -> client
    Welcome { id: u8 },
    Reject { reason: String },
    Player(PlayerInfo),
    Paint(PaintRecord),
    Notice { text: String },
    Correct { pos: [f32; 3] },
}

fn kind_code(k: GraffitiKind) -> u8 {
    match k {
        GraffitiKind::Tag => 0,
        GraffitiKind::ThrowUp => 1,
        GraffitiKind::Piece => 2,
        GraffitiKind::Poster => 3,
        GraffitiKind::Sticker => 4,
    }
}

struct Out(Vec<u8>);
impl Out {
    fn u8(&mut self, v: u8) { self.0.push(v) }
    fn u16(&mut self, v: u16) { self.0.extend(v.to_le_bytes()) }
    fn u32(&mut self, v: u32) { self.0.extend(v.to_le_bytes()) }
    fn i32(&mut self, v: i32) { self.0.extend(v.to_le_bytes()) }
    fn f32(&mut self, v: f32) { self.0.extend(v.to_le_bytes()) }
    fn floats(&mut self, v: &[f32]) { v.iter().for_each(|f| self.f32(*f)) }
    fn text(&mut self, s: &str) {
        let s: String = s.chars().take(160).collect();
        self.u16(s.len() as u16);
        self.0.extend(s.as_bytes());
    }
}

/// Reader over untrusted bytes: every step can fail, none can panic.
struct In<'a>(&'a [u8]);
impl<'a> In<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        if n > self.0.len() { return None; }
        let (a, b) = self.0.split_at(n);
        self.0 = b;
        Some(a)
    }
    fn array<const N: usize>(&mut self) -> Option<[u8; N]> { self.take(N)?.try_into().ok() }
    fn u8(&mut self) -> Option<u8> { Some(self.array::<1>()?[0]) }
    fn u16(&mut self) -> Option<u16> { Some(u16::from_le_bytes(self.array()?)) }
    fn u32(&mut self) -> Option<u32> { Some(u32::from_le_bytes(self.array()?)) }
    fn i32(&mut self) -> Option<i32> { Some(i32::from_le_bytes(self.array()?)) }
    fn f32(&mut self) -> Option<f32> {
        Some(f32::from_le_bytes(self.array()?)).filter(|f| f.is_finite())
    }
    fn floats<const N: usize>(&mut self) -> Option<[f32; N]> {
        let mut v = [0.0; N];
        for f in &mut v { *f = self.f32()?; }
        Some(v)
    }
    fn text(&mut self) -> Option<String> {
        let n = self.u16()? as usize;
        String::from_utf8(self.take(n)?.to_vec()).ok()
    }
    fn kind(&mut self) -> Option<GraffitiKind> {
        Some(match self.u8()? {
            0 => GraffitiKind::Tag,
            1 => GraffitiKind::ThrowUp,
            2 => GraffitiKind::Piece,
            3 => GraffitiKind::Poster,
            4 => GraffitiKind::Sticker,
            _ => return None,
        })
    }
    fn slot(&mut self) -> Option<u8> { self.u8().filter(|i| (*i as usize) < MAX_PLAYERS) }
}

impl Msg {
    /// One frame: two length bytes, then the message.
    pub fn encode(&self) -> Vec<u8> {
        let mut o = Out(vec![0, 0]);
        match self {
            Msg::Hello { tag } => { o.u8(1); o.u32(MAGIC); o.u16(VERSION); o.text(tag); }
            Msg::State { pos, yaw } => { o.u8(2); o.floats(pos); o.f32(*yaw); }
            Msg::PaintRequest { wall_id, kind, uv } => { o.u8(3); o.u32(*wall_id); o.u8(kind_code(*kind)); o.floats(uv); }
            Msg::Buy { paste } => { o.u8(4); o.u8(*paste as u8); }
            Msg::Welcome { id } => { o.u8(10); o.u8(*id); }
            Msg::Reject { reason } => { o.u8(11); o.text(reason); }
            Msg::Player(p) => {
                o.u8(12); o.u8(p.id); o.u8(p.human as u8); o.text(&p.name); o.text(&p.tag);
                o.floats(&p.pos); o.f32(p.yaw);
                for v in [p.fame, p.respect, p.money, p.cans, p.posters, p.stickers] { o.i32(v); }
                o.f32(p.heat);
            }
            Msg::Paint(r) => {
                o.u8(13); o.u8(r.owner); o.u32(r.wall_id); o.u8(kind_code(r.kind));
                o.floats(&[r.uv.x, r.uv.y]); o.text(&r.name); o.text(&r.tag); o.u8(r.replay as u8);
            }
            Msg::Notice { text } => { o.u8(14); o.text(text); }
            Msg::Correct { pos } => { o.u8(15); o.floats(pos); }
        }
        let n = (o.0.len() - 2) as u16;
        o.0[..2].copy_from_slice(&n.to_le_bytes());
        o.0
    }

    pub fn decode(body: &[u8]) -> Option<Msg> {
        let mut i = In(body);
        let msg = match i.u8()? {
            1 => {
                if i.u32()? != MAGIC || i.u16()? != VERSION { return None; }
                Msg::Hello { tag: i.text()? }
            }
            2 => Msg::State { pos: i.floats()?, yaw: i.f32()? },
            3 => Msg::PaintRequest { wall_id: i.u32()?, kind: i.kind()?, uv: i.floats()? },
            4 => Msg::Buy { paste: i.u8()? != 0 },
            10 => Msg::Welcome { id: i.slot()? },
            11 => Msg::Reject { reason: i.text()? },
            12 => Msg::Player(PlayerInfo {
                id: i.slot()?, human: i.u8()? != 0, name: i.text()?, tag: i.text()?,
                pos: i.floats()?, yaw: i.f32()?,
                fame: i.i32()?, respect: i.i32()?, money: i.i32()?,
                cans: i.i32()?, posters: i.i32()?, stickers: i.i32()?, heat: i.f32()?,
            }),
            13 => {
                let (owner, wall_id, kind) = (i.slot()?, i.u32()?, i.kind()?);
                let uv: [f32; 2] = i.floats()?;
                Msg::Paint(PaintRecord {
                    owner, wall_id, kind, uv: Vec2::new(uv[0], uv[1]),
                    name: i.text()?, tag: i.text()?, replay: i.u8()? != 0,
                })
            }
            14 => Msg::Notice { text: i.text()? },
            15 => Msg::Correct { pos: i.floats()? },
            _ => return None,
        };
        i.0.is_empty().then_some(msg)
    }
}

/// Writer names are limited to what art.rs can draw.
pub fn clean_tag(raw: &str) -> String {
    let t: String = raw.chars().filter(char::is_ascii_alphanumeric).take(8).collect();
    if t.is_empty() { "TOY".into() } else { t.to_ascii_uppercase() }
}

fn read_msg(stream: &mut TcpStream) -> io::Result<Msg> {
    let bad = || io::Error::new(io::ErrorKind::InvalidData, "bad message (different game version?)");
    let mut len = [0u8; 2];
    stream.read_exact(&mut len)?;
    let n = u16::from_le_bytes(len) as usize;
    if n == 0 || n > MAX_FRAME { return Err(bad()); }
    let mut body = vec![0u8; n];
    stream.read_exact(&mut body)?;
    Msg::decode(&body).ok_or_else(bad)
}

/// Sending never blocks the game: bytes go to a thread that writes them.
/// Dropping the Link flushes what is queued, then closes the socket.
pub struct Link(SyncSender<Vec<u8>>);

impl Link {
    fn open(mut stream: TcpStream) -> Link {
        let (tx, rx) = sync_channel::<Vec<u8>>(2048);
        std::thread::spawn(move || {
            let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
            for bytes in rx {
                if stream.write_all(&bytes).is_err() { break; }
            }
            let _ = stream.shutdown(Shutdown::Both);
        });
        Link(tx)
    }
    /// False if the other side has gone or is hopelessly behind.
    fn send(&self, bytes: Vec<u8>) -> bool {
        self.0.try_send(bytes).is_ok()
    }
}

// --------------------------------------------------------------- session

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NetMode {
    Solo,
    Host,
    Client,
}

enum HostEvent {
    Hello(u64, String, Link),
    Msg(u64, Msg),
    Gone(u64),
}

struct Remote {
    conn: u64,
    link: Link,
    last_state: f32,
    last_paint: f32,
    story: StoryState,
}

#[derive(Resource)]
pub struct Session {
    pub mode: NetMode,
    pub local_id: u8,
    pub local_tag: String,
    pub port: u16,
    /// This machine's address on the local network, for friends to type.
    pub address: String,
    clock: f32,
    since_send: f32,
    since_stats: f32,
    // host
    events: Option<Mutex<Receiver<HostEvent>>>,
    remotes: HashMap<u8, Remote>,
    history: Vec<PaintRecord>,
    // client
    to_host: Option<Link>,
    from_host: Option<Mutex<Receiver<Msg>>>,
    targets: HashMap<u8, (Vec3, f32)>,
}

impl Session {
    fn new(mode: NetMode, local_id: u8, tag: &str) -> Self {
        Self {
            mode, local_id, local_tag: clean_tag(tag), port: 0, address: String::new(),
            clock: 0.0, since_send: 0.0, since_stats: 0.0,
            events: None, remotes: HashMap::new(), history: Vec::new(),
            to_host: None, from_host: None, targets: HashMap::new(),
        }
    }

    pub fn solo() -> Self {
        Self::new(NetMode::Solo, 0, LOCAL_TAG)
    }

    /// True on the machine that decides what happens (solo or host).
    pub fn authority(&self) -> bool {
        self.mode != NetMode::Client
    }

    pub fn host(tag: &str, port: u16) -> io::Result<Self> {
        let listener = TcpListener::bind(("0.0.0.0", port))?;
        let mut s = Self::new(NetMode::Host, 0, tag);
        s.port = listener.local_addr()?.port();
        s.address = local_address();
        let (tx, rx) = sync_channel(512);
        s.events = Some(Mutex::new(rx));
        std::thread::spawn(move || {
            let waiting = Arc::new(AtomicUsize::new(0));
            for (conn, stream) in (1u64..).zip(listener.incoming()) {
                let Ok(mut stream) = stream else { continue };
                // cap half-open connections so strangers cannot pile up threads
                if waiting.load(Ordering::SeqCst) >= 16 { continue; }
                waiting.fetch_add(1, Ordering::SeqCst);
                let (tx, waiting) = (tx.clone(), waiting.clone());
                std::thread::spawn(move || {
                    let _ = stream.set_nodelay(true);
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                    let hello = read_msg(&mut stream);
                    waiting.fetch_sub(1, Ordering::SeqCst);
                    let Ok(Msg::Hello { tag }) = hello else { return };
                    let Ok(writer) = stream.try_clone() else { return };
                    if tx.send(HostEvent::Hello(conn, tag, Link::open(writer))).is_err() { return; }
                    let _ = stream.set_read_timeout(Some(SILENCE));
                    while let Ok(msg) = read_msg(&mut stream) {
                        if tx.send(HostEvent::Msg(conn, msg)).is_err() { return; }
                    }
                    let _ = tx.send(HostEvent::Gone(conn));
                });
            }
        });
        Ok(s)
    }

    pub fn join(address: &str, tag: &str) -> io::Result<Self> {
        let address = if address.contains(':') { address.to_string() } else { format!("{address}:{DEFAULT_PORT}") };
        let target = address.to_socket_addrs()?.next()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "address not found"))?;
        let mut stream = TcpStream::connect_timeout(&target, Duration::from_secs(8))?;
        stream.set_nodelay(true)?;
        stream.set_read_timeout(Some(SILENCE))?;
        let link = Link::open(stream.try_clone()?);
        link.send(Msg::Hello { tag: clean_tag(tag) }.encode());
        // the host answers once its game loop is running
        let id = match read_msg(&mut stream)? {
            Msg::Welcome { id } => id,
            Msg::Reject { reason } => return Err(io::Error::new(io::ErrorKind::ConnectionRefused, reason)),
            _ => return Err(io::Error::new(io::ErrorKind::InvalidData, "unexpected reply")),
        };
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            while let Ok(msg) = read_msg(&mut stream) {
                if tx.send(msg).is_err() { break; }
            }
        });
        let mut s = Self::new(NetMode::Client, id, tag);
        s.to_host = Some(link);
        s.from_host = Some(Mutex::new(rx));
        Ok(s)
    }

    /// `cargo run -- ...` arguments to a session.
    pub fn from_args(args: &[String]) -> Result<Self, String> {
        let arg = |i: usize| args.get(i).map(String::as_str);
        match arg(0) {
            None => Ok(Self::solo()),
            Some("host") => {
                let port = match arg(2) {
                    Some(p) => p.parse().map_err(|_| format!("bad port: {p}"))?,
                    None => DEFAULT_PORT,
                };
                Self::host(arg(1).unwrap_or(LOCAL_TAG), port).map_err(|e| format!("cannot host: {e}"))
            }
            Some("join") => {
                let address = arg(1).ok_or("usage: join ADDRESS [TAG]")?;
                Self::join(address, arg(2).unwrap_or(LOCAL_TAG)).map_err(|e| format!("cannot join {address}: {e}"))
            }
            Some(other) => Err(format!("unknown option '{other}' (use: host [TAG] [PORT] | join ADDRESS [TAG])")),
        }
    }

    pub fn status(&self) -> String {
        match self.mode {
            NetMode::Solo => "SOLO".into(),
            NetMode::Host => format!("HOSTING {}:{} - {} joined", self.address, self.port, self.remotes.len()),
            NetMode::Client if self.from_host.is_some() => format!("ONLINE - slot {}", self.local_id + 1),
            NetMode::Client => "DISCONNECTED - restart to rejoin".into(),
        }
    }

    pub fn send_to_host(&self, msg: Msg) {
        if let Some(link) = &self.to_host {
            link.send(msg.encode());
        }
    }

    fn send_to(&mut self, id: u8, msg: &Msg) {
        // a link that cannot keep up is dropped; its reader then reports Gone
        if let Some(r) = self.remotes.get(&id) {
            if !r.link.send(msg.encode()) {
                self.remotes.remove(&id);
            }
        }
    }

    fn broadcast(&mut self, msg: &Msg) {
        let ids: Vec<u8> = self.remotes.keys().copied().collect();
        for id in ids {
            self.send_to(id, msg);
        }
    }

    /// Host: remember an approved paint and tell everyone, in order.
    pub fn publish(&mut self, record: &PaintRecord) {
        if self.mode == NetMode::Host {
            self.history.push(PaintRecord { replay: true, ..record.clone() });
            self.broadcast(&Msg::Paint(record.clone()));
        }
    }

    pub fn notify(&mut self, id: u8, text: &str) {
        self.send_to(id, &Msg::Notice { text: text.to_string() });
    }

    /// Story progress the host keeps for each joined player, to pay rewards.
    pub fn stories(&mut self) -> impl Iterator<Item = (u8, &mut StoryState)> {
        self.remotes.iter_mut().map(|(id, r)| (*id, &mut r.story))
    }
}

/// Asks the system which address it would use to reach the internet.
/// Nothing is sent.
fn local_address() -> String {
    std::net::UdpSocket::bind("0.0.0.0:0")
        .and_then(|s| {
            s.connect("192.0.2.1:9")?;
            s.local_addr()
        })
        .map(|a| a.ip().to_string())
        .unwrap_or_else(|_| "your address".into())
}

// ------------------------------------------------------------ host rules

/// Would the host accept this paint from a writer standing at `pos`?
/// Mirrors find_target_wall with a little slack for lag.
pub fn validate_paint_request(
    walls: &[WallSurface],
    pos: Vec3,
    wall_id: u32,
    uv: Vec2,
    kind: GraffitiKind,
) -> Result<(), &'static str> {
    let wall = walls.iter().find(|w| w.id == wall_id).ok_or("unknown wall")?;
    let rel = pos + Vec3::new(0.0, 1.4, 0.0) - wall.center;
    let out = rel.dot(wall.normal);
    let leaning_over = out >= -1.5 && rel.y > 0.2;
    if (out < 0.2 && !leaning_over) || out > kind.reach() + 0.8 {
        return Err("too far from wall");
    }
    if rel.dot(wall.right).abs() > wall.width / 2.0 + 1.8 || rel.y.abs() > wall.height / 2.0 + 3.0 {
        return Err("out of reach");
    }
    if uv.x.abs() > wall.width / 2.0 || uv.y.abs() > wall.height / 2.0 {
        return Err("outside wall");
    }
    Ok(())
}

/// A move the game could really make: sprint, jump, fall, mantle, plank step.
fn plausible_move(from: Vec3, to: Vec3, seconds: f32) -> bool {
    let t = seconds.clamp(0.0, 2.0);
    let flat = Vec2::new(to.x - from.x, to.z - from.z).length();
    to.x.abs() <= CITY_HALF && to.z.abs() <= CITY_HALF && (-0.5..=60.0).contains(&to.y)
        && flat <= 14.0 * t + 3.0
        && to.y - from.y <= 12.0 * t + 2.5
}

fn info(p: &Player, t: &Transform) -> PlayerInfo {
    PlayerInfo {
        id: p.id, human: p.human, name: p.name.clone(), tag: p.tag.clone(),
        pos: [t.translation.x, t.translation.y, t.translation.z],
        yaw: t.rotation.to_euler(EulerRot::YXZ).0,
        fame: p.fame, respect: p.respect, money: p.money, cans: p.cans,
        posters: p.posters, stickers: p.stickers, heat: p.heat,
    }
}

fn vec3(p: [f32; 3]) -> Vec3 {
    Vec3::new(p[0], p[1], p[2])
}

// --------------------------------------------------------------- systems

/// Runs first each frame: take in whatever arrived.
pub fn receive(
    time: Res<Time>,
    walls: Res<Walls>,
    mut session: ResMut<Session>,
    mut queue: ResMut<PaintQueue>,
    mut log: ResMut<Log>,
    mut players: Query<(&mut Transform, &mut Player, Option<&mut Bot>)>,
) {
    session.clock += time.delta_secs();
    match session.mode {
        NetMode::Solo => {}
        NetMode::Host => host_receive(&mut session, &walls, &mut queue, &mut log, &mut players),
        NetMode::Client => client_receive(&mut session, &mut queue, &mut log, &mut players),
    }
}

fn host_receive(
    session: &mut Session,
    walls: &Walls,
    queue: &mut PaintQueue,
    log: &mut Log,
    players: &mut Query<(&mut Transform, &mut Player, Option<&mut Bot>)>,
) {
    let arrived: Vec<HostEvent> = match &session.events {
        Some(rx) => rx.lock().map(|rx| rx.try_iter().take(256).collect()).unwrap_or_default(),
        None => return,
    };
    let now = session.clock;
    for event in arrived {
        match event {
            HostEvent::Hello(conn, tag, link) => {
                let free = (1..MAX_PLAYERS as u8).find(|id| !session.remotes.contains_key(id));
                let Some(id) = free else {
                    link.send(Msg::Reject { reason: "the game is full".into() }.encode());
                    continue;
                };
                let tag = clean_tag(&tag);
                // welcome, the city as it stands, then everything painted so far
                let mut hello = Msg::Welcome { id }.encode();
                for (mut t, mut p, _) in players.iter_mut() {
                    if p.id == id {
                        // same spot the joiner spawns at on its own screen
                        t.translation = crate::player::spawn_point(id);
                        p.reset();
                        p.human = true;
                        p.name = tag.clone();
                        p.tag = tag.clone();
                        log.push(format!("{tag} joined the city."));
                    }
                    hello.extend(Msg::Player(info(&p, &t)).encode());
                }
                link.send(hello);
                let mut walls_so_far = Vec::new();
                for r in &session.history {
                    walls_so_far.extend(Msg::Paint(r.clone()).encode());
                }
                link.send(walls_so_far);
                session.remotes.insert(id, Remote {
                    conn, link, last_state: now, last_paint: -100.0, story: StoryState::default(),
                });
            }
            HostEvent::Msg(conn, msg) => {
                let Some(id) = session.remotes.iter().find(|(_, r)| r.conn == conn).map(|(id, _)| *id) else { continue };
                for (mut t, mut p, _) in players.iter_mut() {
                    if p.id != id { continue; }
                    match &msg {
                        Msg::State { pos, yaw } => {
                            let Some(r) = session.remotes.get_mut(&id) else { continue };
                            if plausible_move(t.translation, vec3(*pos), now - r.last_state) {
                                r.last_state = now;
                                t.translation = vec3(*pos);
                                t.rotation = Quat::from_rotation_y(*yaw);
                            } else {
                                let at = t.translation;
                                session.send_to(id, &Msg::Correct { pos: [at.x, at.y, at.z] });
                            }
                        }
                        Msg::PaintRequest { wall_id, kind, uv } => {
                            let uv = Vec2::new(uv[0], uv[1]);
                            let Some(r) = session.remotes.get_mut(&id) else { continue };
                            let verdict = if now - r.last_paint < kind.paint_time() * 0.7 {
                                Err("too fast")
                            } else if !p.has_supplies(*kind) {
                                Err("no supplies")
                            } else {
                                validate_paint_request(&walls.0, t.translation, *wall_id, uv, *kind)
                            };
                            match verdict {
                                Ok(()) => {
                                    r.last_paint = now;
                                    queue.0.push(PaintRecord {
                                        owner: id, wall_id: *wall_id, kind: *kind, uv,
                                        name: p.name.clone(), tag: p.tag.clone(), replay: false,
                                    });
                                }
                                Err(why) => session.notify(id, &format!("Paint refused: {why}")),
                            }
                        }
                        Msg::Buy { paste } => p.buy(*paste),
                        _ => {}
                    }
                }
            }
            HostEvent::Gone(conn) => {
                session.remotes.retain(|_, r| r.conn != conn);
            }
        }
    }
    // any slot whose owner has gone goes back to its bot
    for (_, mut p, bot) in players.iter_mut() {
        if p.id != 0 && p.human && !session.remotes.contains_key(&p.id) {
            log.push(format!("{} left. A bot takes over.", p.name));
            let (name, tag) = BOT_IDENTITIES[(p.id - 1) as usize];
            p.reset();
            p.human = false;
            p.name = name.into();
            p.tag = tag.into();
            if let Some(mut bot) = bot {
                bot.target_wall = None;
                bot.path.clear();
                bot.wait_timer = 3.0;
            }
        }
    }
}

fn client_receive(
    session: &mut Session,
    queue: &mut PaintQueue,
    log: &mut Log,
    players: &mut Query<(&mut Transform, &mut Player, Option<&mut Bot>)>,
) {
    let mut arrived = Vec::new();
    let mut lost = false;
    if let Some(rx) = &session.from_host {
        if let Ok(rx) = rx.lock() {
            loop {
                match rx.try_recv() {
                    Ok(m) => arrived.push(m),
                    Err(e) => {
                        lost = e == std::sync::mpsc::TryRecvError::Disconnected;
                        break;
                    }
                }
            }
        }
    }
    for msg in arrived {
        match msg {
            Msg::Player(i) => {
                for (mut t, mut p, _) in players.iter_mut() {
                    if p.id != i.id { continue; }
                    let mine = i.id == session.local_id;
                    // first sighting of my own slot: go where the host put it
                    if mine && !session.targets.contains_key(&i.id) {
                        t.translation = vec3(i.pos);
                    }
                    session.targets.insert(i.id, (vec3(i.pos), i.yaw));
                    p.human = i.human;
                    p.name = i.name.clone();
                    p.tag = i.tag.clone();
                    p.fame = i.fame;
                    p.respect = i.respect;
                    p.money = i.money;
                    p.cans = i.cans;
                    p.posters = i.posters;
                    p.stickers = i.stickers;
                    p.heat = i.heat;
                }
            }
            Msg::Paint(record) => queue.0.push(record),
            Msg::Notice { text } => log.push(text),
            Msg::Correct { pos } => {
                for (mut t, p, _) in players.iter_mut() {
                    if p.id == session.local_id { t.translation = vec3(pos); }
                }
            }
            _ => {}
        }
    }
    if lost {
        session.from_host = None;
        session.to_host = None;
        log.push("Lost the connection to the host.".to_string());
    }
    // glide the others toward where the host last saw them
    for (mut t, p, _) in players.iter_mut() {
        if p.id == session.local_id { continue; }
        if let Some((pos, yaw)) = session.targets.get(&p.id) {
            let gap = *pos - t.translation;
            t.translation = if gap.length() > 8.0 { *pos } else { t.translation + gap * 0.3 };
            t.rotation = Quat::from_rotation_y(*yaw);
        }
    }
}

/// Runs last each frame: tell the other side where things stand.
pub fn send(
    time: Res<Time>,
    mut session: ResMut<Session>,
    players: Query<(&mut Transform, &mut Player, Option<&mut Bot>)>,
) {
    session.since_send += time.delta_secs();
    session.since_stats += time.delta_secs();
    if session.since_send < 0.05 {
        return;
    }
    session.since_send = 0.0;
    match session.mode {
        NetMode::Solo => {}
        NetMode::Client => {
            for (t, p, _) in players.iter() {
                if p.id == session.local_id {
                    let i = info(p, t);
                    session.send_to_host(Msg::State { pos: i.pos, yaw: i.yaw });
                }
            }
        }
        NetMode::Host => {
            // everything about everyone, 20 times a second: under 2 KB a go
            let mut all = Vec::new();
            for (t, p, _) in players.iter() {
                all.extend(Msg::Player(info(p, t)).encode());
            }
            session.remotes.retain(|_, r| r.link.send(all.clone()));
        }
    }
}

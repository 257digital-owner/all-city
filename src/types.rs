use bevy::prelude::*;

pub const MAX_PLAYERS: usize = 8;
pub const CITY_HALF: f32 = 170.0;
/// What you write. Letters A-Z and digits, up to 8. Change it here and
/// every tag, throw-up, piece, poster and sticker of yours changes.
pub const LOCAL_TAG: &str = "ACE";
pub const CAN_PACK_PRICE: i32 = 20;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum GraffitiKind {
    Tag,
    ThrowUp,
    Piece,
    Poster,
    Sticker,
}

impl GraffitiKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Tag => "TAG",
            Self::ThrowUp => "THROW-UP",
            Self::Piece => "PIECE",
            Self::Poster => "POSTER",
            Self::Sticker => "STICKER",
        }
    }
    /// Width, height in metres on the wall.
    pub fn size(self) -> Vec2 {
        match self {
            Self::Tag => Vec2::new(2.4, 0.8),
            Self::ThrowUp => Vec2::new(4.5, 2.2),
            Self::Piece => Vec2::new(9.0, 4.0),
            Self::Poster => Vec2::new(1.6, 2.4),
            Self::Sticker => Vec2::new(0.55, 0.55),
        }
    }
    pub fn paint_time(self) -> f32 {
        match self {
            Self::Tag => 0.8,
            Self::ThrowUp => 3.0,
            Self::Piece => 8.0,
            Self::Poster => 1.8,
            Self::Sticker => 0.35,
        }
    }
    pub fn can_cost(self) -> i32 {
        match self {
            Self::Tag => 1,
            Self::ThrowUp => 2,
            Self::Piece => 5,
            Self::Poster | Self::Sticker => 0,
        }
    }
    pub fn base_fame(self) -> i32 {
        match self {
            Self::Tag => 10,
            Self::ThrowUp => 35,
            Self::Piece => 120,
            Self::Poster => 18,
            Self::Sticker => 6,
        }
    }
    pub fn reach(self) -> f32 {
        match self {
            Self::Piece => 5.5,
            Self::Sticker => 3.0,
            _ => 4.2,
        }
    }
}

/// The core graffiti etiquette rule. Bigger / more work legitimately goes
/// over smaller work. A tag over a piece is a cross-out: it works, but it
/// is disrespect and starts beef.
pub fn is_legit_go_over(attacker: GraffitiKind, victim: GraffitiKind) -> bool {
    use GraffitiKind::*;
    match (attacker, victim) {
        (Piece, _) => true,
        (ThrowUp, Piece) => false,
        (ThrowUp, _) => true,
        (Tag, Sticker) => true,
        (Poster, Sticker) => true,
        (Sticker, Sticker) => true,
        _ => false,
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Zone {
    Ground,
    Alley,
    Scaffold,
    Heaven,   // top band of a building side
    Rooftop,  // bulkheads / stair houses on roofs
    Billboard,
}

impl Zone {
    pub fn label(self) -> &'static str {
        match self {
            Self::Ground => "STREET",
            Self::Alley => "ALLEY",
            Self::Scaffold => "SCAFFOLD",
            Self::Heaven => "HEAVEN",
            Self::Rooftop => "ROOFTOP",
            Self::Billboard => "BILLBOARD",
        }
    }
    pub fn fame_mult(self) -> f32 {
        match self {
            Self::Ground => 1.0,
            Self::Alley => 0.8,
            Self::Scaffold => 1.6,
            Self::Heaven => 2.2,
            Self::Rooftop => 1.8,
            Self::Billboard => 3.0,
        }
    }
    pub fn is_high(self) -> bool {
        matches!(self, Self::Scaffold | Self::Heaven | Self::Rooftop | Self::Billboard)
    }
}

pub fn district_at(pos: Vec3) -> &'static str {
    if pos.x.abs() < 36.0 && pos.z.abs() < 36.0 {
        "The Plaza"
    } else if pos.x >= 0.0 && pos.z < 0.0 {
        "Downtown"
    } else if pos.x < 0.0 && pos.z < 0.0 {
        "Uptown"
    } else if pos.x < 0.0 {
        "The Yards"
    } else {
        "The Docks"
    }
}

pub fn district_mult(district: &str) -> f32 {
    match district {
        "Downtown" => 1.5,
        "The Plaza" => 1.3,
        "Uptown" => 1.2,
        "The Docks" => 1.1,
        _ => 1.0,
    }
}

#[derive(Component, Clone)]
pub struct Player {
    pub id: u8,
    pub name: String,
    pub tag: String,
    pub color: Color,
    pub is_local: bool,
    pub fame: i32,
    pub respect: i32,
    pub money: i32,
    pub cans: i32,
    pub posters: i32,
    pub stickers: i32,
    pub heat: f32,
    /// A person is driving this slot; bots leave it alone.
    pub human: bool,
}

impl Player {
    pub fn has_supplies(&self, kind: GraffitiKind) -> bool {
        match kind {
            GraffitiKind::Poster => self.posters > 0,
            GraffitiKind::Sticker => self.stickers > 0,
            _ => self.cans >= kind.can_cost(),
        }
    }
    pub fn use_supplies(&mut self, kind: GraffitiKind) {
        match kind {
            GraffitiKind::Poster => self.posters -= 1,
            GraffitiKind::Sticker => self.stickers -= 1,
            k => self.cans -= k.can_cost(),
        }
    }
    /// B buys cans, V buys posters and stickers.
    pub fn buy(&mut self, paste: bool) {
        if !paste && self.money >= CAN_PACK_PRICE {
            self.money -= CAN_PACK_PRICE;
            self.cans += 6;
        } else if paste && self.money >= 15 {
            self.money -= 15;
            self.posters += 6;
            self.stickers += 20;
        }
    }
    /// Fresh stats, for when a slot changes hands.
    pub fn reset(&mut self) {
        self.fame = 0;
        self.respect = 50;
        self.money = 100;
        self.cans = 12;
        self.posters = 6;
        self.stickers = 20;
        self.heat = 0.0;
    }
}

/// One approved (or about to be applied) paint. The same record drives the
/// wall on every machine.
#[derive(Clone, Debug, PartialEq)]
pub struct PaintRecord {
    pub owner: u8,
    pub wall_id: u32,
    pub kind: GraffitiKind,
    pub uv: Vec2,
    pub name: String,
    pub tag: String,
    /// History sent to a late joiner: show it, but it is not news.
    pub replay: bool,
}

#[derive(Resource, Default)]
pub struct PaintQueue(pub Vec<PaintRecord>);

#[derive(Component)]
pub struct LocalPlayer;

#[derive(Component)]
pub struct MainCamera;

#[derive(Component)]
pub struct HudText;

#[derive(Component, Default)]
pub struct Motor {
    pub vy: f32,
    pub grounded: bool,
    pub climbing: bool,
    pub climb_id: Option<u32>,
}

#[derive(Component)]
pub struct Bot {
    pub target_wall: Option<u32>,
    pub kind: GraffitiKind,
    pub paint_timer: f32,
    pub wait_timer: f32,
    /// Street waypoints still to walk, next one first. Empty = arrived.
    pub path: Vec<Vec3>,
    /// Safety net: seconds since this rival last made real progress.
    pub stuck_timer: f32,
    pub last_pos: Vec3,
}

#[derive(Clone)]
pub struct WallSurface {
    pub id: u32,
    pub center: Vec3,
    pub normal: Vec3,
    pub right: Vec3,
    pub width: f32,
    pub height: f32,
    pub zone: Zone,
    pub district: &'static str,
    pub fame_mult: f32,
}

#[derive(Resource, Default)]
pub struct Walls(pub Vec<WallSurface>);

#[derive(Clone)]
pub struct BuildingBox {
    pub min: Vec3,
    pub max: Vec3,
}

#[derive(Resource, Default)]
pub struct Buildings(pub Vec<BuildingBox>);

#[derive(Clone)]
pub struct Platform {
    pub min: Vec3,
    pub max: Vec3, // max.y is the walkable top
}

#[derive(Resource, Default)]
pub struct Platforms(pub Vec<Platform>);

#[derive(Clone)]
pub struct Climbable {
    pub id: u32,
    pub base: Vec3,    // ground point, outside the wall
    pub top: Vec3,     // roof edge point
    pub outward: Vec3, // away from building
}

#[derive(Resource, Default)]
pub struct Climbables(pub Vec<Climbable>);

#[derive(Component, Clone)]
pub struct Graffiti {
    pub wall_id: u32,
    pub owner: u8,
    pub kind: GraffitiKind,
    pub uv_center: Vec2, // metres from wall centre: x = right, y = up
    pub size: Vec2,
    pub layer: u32, // creation order on the wall: the go-over truth
    pub depth: u32, // how many visible works it sits on: only sets the 3D offset
    pub fame: i32,  // what the work is worth, not what it paid out
    pub active: bool,
    pub covered: f32, // 0.0 .. 1.0 of this piece covered by later work
}

#[derive(Resource)]
pub struct PaintState {
    pub selected: GraffitiKind,
    pub progress: f32,
    pub target_wall: Option<u32>,
    pub prompt: String,
}

impl Default for PaintState {
    fn default() -> Self {
        Self {
            selected: GraffitiKind::Tag,
            progress: 0.0,
            target_wall: None,
            prompt: String::new(),
        }
    }
}

#[derive(Resource)]
pub struct CameraRig {
    pub yaw: f32,
    pub pitch: f32,
}

impl Default for CameraRig {
    fn default() -> Self {
        Self { yaw: 0.0, pitch: 0.35 }
    }
}

#[derive(Clone, Debug)]
pub enum GameEvent {
    Painted {
        player: u8,
        kind: GraffitiKind,
        wall_id: u32,
        zone: Zone,
        district: String,
    },
    WentOver {
        attacker: u8,
        victim: u8,
        attacker_kind: GraffitiKind,
        victim_kind: GraffitiKind,
        legit: bool,
    },
}

#[derive(Resource, Default)]
pub struct EventQueue(pub Vec<GameEvent>);

#[derive(Resource, Default)]
pub struct Log(pub Vec<String>);

impl Log {
    pub fn push(&mut self, msg: impl Into<String>) {
        self.0.push(msg.into());
        if self.0.len() > 30 {
            self.0.remove(0);
        }
    }
}

/// Tiny deterministic RNG so the prototype needs no extra crates.
#[derive(Resource)]
pub struct Rng(pub u64);

impl Rng {
    pub fn next_u32(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        (x >> 32) as u32
    }
    pub fn f32(&mut self) -> f32 {
        (self.next_u32() % 10_000) as f32 / 10_000.0
    }
    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + self.f32() * (hi - lo)
    }
    pub fn usize(&mut self, n: usize) -> usize {
        if n == 0 { 0 } else { (self.next_u32() as usize) % n }
    }
}

pub fn hash2(x: i32, z: i32) -> u32 {
    let mut h = (x.wrapping_mul(374_761_393) ^ z.wrapping_mul(668_265_263)) as u32;
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    h ^ (h >> 16)
}

pub fn player_color(id: u8) -> Color {
    match id % 8 {
        0 => Color::srgb(0.95, 0.15, 0.20),
        1 => Color::srgb(0.10, 0.55, 1.00),
        2 => Color::srgb(1.00, 0.80, 0.05),
        3 => Color::srgb(0.15, 0.90, 0.35),
        4 => Color::srgb(0.75, 0.25, 1.00),
        5 => Color::srgb(1.00, 0.45, 0.05),
        6 => Color::srgb(0.05, 0.90, 0.90),
        _ => Color::srgb(1.00, 0.35, 0.75),
    }
}

pub const BOT_IDENTITIES: [(&str, &str); 7] = [
    ("Vex", "VEX"),
    ("Mira", "MIRA"),
    ("Slate", "SL8"),
    ("Juno", "JUNO"),
    ("Rook", "ROOK"),
    ("Pale", "PALE"),
    ("Nyx", "NYX"),
];

/// Highest walkable surface under `pos` that is no more than `max_step`
/// above the player's feet. This is what makes roofs, dumpsters, scaffold
/// planks and AC units standable without a physics engine.
pub fn support_height(pos: Vec3, buildings: &[BuildingBox], platforms: &[Platform], max_step: f32) -> f32 {
    let mut ground = 0.0f32;
    for b in buildings {
        if pos.x >= b.min.x && pos.x <= b.max.x && pos.z >= b.min.z && pos.z <= b.max.z {
            if b.max.y <= pos.y + max_step && b.max.y > ground {
                ground = b.max.y;
            }
        }
    }
    for p in platforms {
        if pos.x >= p.min.x && pos.x <= p.max.x && pos.z >= p.min.z && pos.z <= p.max.z {
            if p.max.y <= pos.y + max_step && p.max.y > ground {
                ground = p.max.y;
            }
        }
    }
    ground
}

/// Push a point (player feet, radius ~0.45) out of building AABBs.
/// Skipped when the player is at/above the roof, so rooftops stay walkable.
pub fn resolve_buildings(pos: &mut Vec3, buildings: &[BuildingBox]) {
    let r = 0.45;
    for b in buildings {
        if pos.y >= b.max.y - 0.4 {
            continue; // on the roof
        }
        if pos.y + 1.7 <= b.min.y {
            continue; // underneath (bulkhead seen from the street)
        }
        if pos.x > b.min.x - r && pos.x < b.max.x + r && pos.z > b.min.z - r && pos.z < b.max.z + r {
            let push_left = (pos.x - (b.min.x - r)).abs();
            let push_right = ((b.max.x + r) - pos.x).abs();
            let push_back = (pos.z - (b.min.z - r)).abs();
            let push_front = ((b.max.z + r) - pos.z).abs();
            let m = push_left.min(push_right).min(push_back).min(push_front);
            if m == push_left {
                pos.x = b.min.x - r;
            } else if m == push_right {
                pos.x = b.max.x + r;
            } else if m == push_back {
                pos.z = b.min.z - r;
            } else {
                pos.z = b.max.z + r;
            }
        }
    }
}

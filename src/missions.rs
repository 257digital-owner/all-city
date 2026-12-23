//! Story mode (7 chapters) + rotating side missions.
//! Both are driven purely by GameEvents, so they work identically
//! whether the paint came from you, a bot, or a networked player.

use crate::net::Session;
use crate::types::*;
use bevy::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SideKind {
    TagsInDistrict,
    ThrowUps,
    RooftopPiece,
    Stickers,
    Posters,
    LegitGoOver,
    HighSpots,
}

#[derive(Clone)]
pub struct SideMission {
    pub title: String,
    pub kind: SideKind,
    pub target: i32,
    pub progress: i32,
    pub district: Option<String>,
    pub reward_money: i32,
    pub reward_cans: i32,
}

fn make_side(n: u32) -> SideMission {
    let districts = ["Downtown", "Uptown", "The Yards", "The Docks", "The Plaza"];
    let district = districts[(n as usize) % districts.len()];
    match n % 7 {
        0 => SideMission {
            title: format!("Hit 6 tags in {district}"),
            kind: SideKind::TagsInDistrict, target: 6, progress: 0,
            district: Some(district.into()), reward_money: 60, reward_cans: 4,
        },
        1 => SideMission {
            title: "Throw up 3 throw-ups anywhere".into(),
            kind: SideKind::ThrowUps, target: 3, progress: 0,
            district: None, reward_money: 70, reward_cans: 5,
        },
        2 => SideMission {
            title: "Paint a PIECE on a rooftop, heaven or billboard".into(),
            kind: SideKind::RooftopPiece, target: 1, progress: 0,
            district: None, reward_money: 150, reward_cans: 8,
        },
        3 => SideMission {
            title: "Slap 5 stickers (poles count)".into(),
            kind: SideKind::Stickers, target: 5, progress: 0,
            district: None, reward_money: 40, reward_cans: 2,
        },
        4 => SideMission {
            title: "Wheatpaste 4 posters".into(),
            kind: SideKind::Posters, target: 4, progress: 0,
            district: None, reward_money: 55, reward_cans: 3,
        },
        5 => SideMission {
            title: "Legitimately go over a rival (bigger work over smaller)".into(),
            kind: SideKind::LegitGoOver, target: 1, progress: 0,
            district: None, reward_money: 90, reward_cans: 6,
        },
        _ => SideMission {
            title: "Hit 2 high spots (scaffold / heaven / roof / billboard)".into(),
            kind: SideKind::HighSpots, target: 2, progress: 0,
            district: None, reward_money: 100, reward_cans: 6,
        },
    }
}

#[derive(Resource)]
pub struct StoryState {
    pub chapter: usize,
    pub tags: i32,
    pub throwups: i32,
    pub pieces: i32,
    pub paste: i32, // posters + stickers
    pub high_spots: i32,
    pub legit_go_overs: i32,
    pub districts: Vec<String>,
    pub beef_rival: Option<u8>,
    pub reclaimed: bool,
    pub side: SideMission,
    pub side_completed: u32,
}

impl Default for StoryState {
    fn default() -> Self {
        Self {
            chapter: 0,
            tags: 0, throwups: 0, pieces: 0, paste: 0,
            high_spots: 0, legit_go_overs: 0,
            districts: Vec::new(),
            beef_rival: None,
            reclaimed: false,
            side: make_side(0),
            side_completed: 0,
        }
    }
}

pub fn chapter_title(chapter: usize) -> &'static str {
    match chapter {
        0 => "CH 1: FIRST TAG",
        1 => "CH 2: THROWIE SEASON",
        2 => "CH 3: ROOFTOP HEAVEN",
        3 => "CH 4: BEEF",
        4 => "CH 5: POSTER RUN",
        5 => "CH 6: ALL CITY",
        6 => "CH 7: KING BATTLE",
        _ => "ALL CITY KING - FREE ROAM",
    }
}

pub fn objective_text(story: &StoryState) -> String {
    match story.chapter {
        0 => format!("{} - paint 3 tags (1, hold F on a wall) [{}/3]", chapter_title(0), story.tags),
        1 => format!("{} - paint 5 throw-ups (2) [{}/5]", chapter_title(1), story.throwups),
        2 => format!("{} - climb a ladder (E), paint 2 high spots [{}/2]", chapter_title(2), story.high_spots),
        3 => match story.beef_rival {
            Some(r) => format!("{} - player {} went over you. Go back over THEM, or paint 3 pieces [{}/3]",
                chapter_title(3), r + 1, story.pieces),
            None => format!("{} - get noticed: paint pieces until a rival goes over you [{}/3]",
                chapter_title(3), story.pieces),
        },
        4 => format!("{} - posters (4) + stickers (5): 8 total [{}/8]", chapter_title(4), story.paste),
        5 => format!("{} - paint in 5 districts [{}/5] {:?}", chapter_title(5), story.districts.len(), story.districts),
        6 => format!("{} - 3 pieces [{}/3] + 2 legit go-overs [{}/2]",
            chapter_title(6), story.pieces, story.legit_go_overs),
        _ => format!("{} - hold the city. Rivals will keep going over you.", chapter_title(7)),
    }
}

pub fn side_text(story: &StoryState) -> String {
    format!("SIDE: {} [{}/{}]  (${} + {} cans)",
        story.side.title, story.side.progress, story.side.target,
        story.side.reward_money, story.side.reward_cans)
}

fn chapter_complete(story: &StoryState) -> bool {
    match story.chapter {
        0 => story.tags >= 3,
        1 => story.throwups >= 5,
        2 => story.high_spots >= 2,
        3 => story.reclaimed || story.pieces >= 3,
        4 => story.paste >= 8,
        5 => story.districts.len() >= 5,
        6 => story.pieces >= 3 && story.legit_go_overs >= 2,
        _ => false,
    }
}

/// Move one writer's story along. Returns (money, cans) earned. The host
/// runs this for every joined player too, so it is the one paying.
pub fn advance(story: &mut StoryState, drained: &[GameEvent], me: u8, log: &mut Log) -> (i32, i32) {
    let mut reward_money = 0;
    let mut reward_cans = 0;

    for event in drained.iter().cloned() {
        match event {
            GameEvent::Painted { player, kind, zone, district, .. } => {
                if player != me {
                    continue; // story/side progress is yours; rivals drive beef
                }
                match kind {
                    GraffitiKind::Tag => story.tags += 1,
                    GraffitiKind::ThrowUp => story.throwups += 1,
                    GraffitiKind::Piece => story.pieces += 1,
                    GraffitiKind::Poster | GraffitiKind::Sticker => story.paste += 1,
                }
                if zone.is_high() {
                    story.high_spots += 1;
                }
                if !story.districts.contains(&district) {
                    story.districts.push(district.clone());
                }
                // side mission match?
                let side = &mut story.side;
                let hit = match side.kind {
                    SideKind::TagsInDistrict =>
                        kind == GraffitiKind::Tag
                            && side.district.as_deref() == Some(district.as_str()),
                    SideKind::ThrowUps => kind == GraffitiKind::ThrowUp,
                    SideKind::RooftopPiece => kind == GraffitiKind::Piece && zone.is_high(),
                    SideKind::Stickers => kind == GraffitiKind::Sticker,
                    SideKind::Posters => kind == GraffitiKind::Poster,
                    SideKind::HighSpots => zone.is_high(),
                    SideKind::LegitGoOver => false,
                };
                if hit {
                    side.progress += 1;
                }
            }
            GameEvent::WentOver { attacker, victim, legit, .. } => {
                if victim == me && story.chapter == 3 && story.beef_rival.is_none() {
                    story.beef_rival = Some(attacker);
                    log.push(format!("BEEF: player {} went over you. Answer it.", attacker + 1));
                }
                if attacker == me {
                    if legit {
                        story.legit_go_overs += 1;
                        if story.side.kind == SideKind::LegitGoOver {
                            story.side.progress += 1;
                        }
                    }
                    if story.beef_rival == Some(victim) {
                        story.reclaimed = true;
                        log.push("You answered the beef. Respect.".to_string());
                    }
                }
            }
        }
    }

    // side mission complete?
    if story.side.progress >= story.side.target {
        reward_money += story.side.reward_money;
        reward_cans += story.side.reward_cans;
        log.push(format!("Side mission done: {} (+${}, +{} cans)",
            story.side.title, story.side.reward_money, story.side.reward_cans));
        story.side_completed += 1;
        story.side = make_side(story.side_completed);
    }

    // chapter complete?
    while story.chapter < 7 && chapter_complete(story) {
        log.push(format!("{} complete. +$120, +8 cans.", chapter_title(story.chapter)));
        reward_money += 120;
        reward_cans += 8;
        story.chapter += 1;
        story.tags = 0;
        story.throwups = 0;
        story.pieces = 0;
        story.paste = 0;
        story.high_spots = 0;
        story.legit_go_overs = 0;
        story.districts.clear();
        story.beef_rival = None;
        story.reclaimed = false;
        if story.chapter < 7 {
            log.push(objective_text(story));
        }
    }

    (reward_money, reward_cans)
}

pub fn missions_system(
    mut session: ResMut<Session>,
    mut story: ResMut<StoryState>,
    mut events: ResMut<EventQueue>,
    mut log: ResMut<Log>,
    mut players: Query<&mut Player>,
) {
    let drained: Vec<GameEvent> = std::mem::take(&mut events.0);
    let mine = advance(&mut story, &drained, session.local_id, &mut log);
    if !session.authority() {
        return; // the host pays; stats arrive over the network
    }
    let mut rewards = vec![(session.local_id, mine)];
    let mut unheard = Log::default();
    for (id, theirs) in session.stories() {
        rewards.push((id, advance(theirs, &drained, id, &mut unheard)));
    }
    for mut player in &mut players {
        for (id, (money, cans)) in &rewards {
            if player.id == *id {
                player.money += money;
                player.cans += cans;
            }
        }
    }
}

# ALL CITY - Graffiti Wars

**Play on a phone:** https://257digital-owner.github.io/all-city/ (turn it sideways). Solo against bots; online play needs the computer builds.


8-player open-world graffiti game. Rust + Bevy 0.16 (pinned).

## Run
```
cargo run --release
```
A title screen lets you pick your name and play solo, host or join.
**Esc** frees the mouse (Q then quits), **H** shows the controls.
First build compiles Bevy, takes a while. After that it is fast.

## What is in it
- **8 players**: online with friends, bots filling the empty slots. Rivals walk the
  city, paint, and deliberately go over other people's work, including yours.
- **Open world city**: 5x5 blocks, 5 districts (The Plaza, Downtown,
  Uptown, The Yards, The Docks), streets, alleys, plaza containers.
- **Ground, sides, tops**: every building has paintable wall bands from
  street level up the side to a "heaven" band under the roof. Ladders
  (E) climb to roofs, scaffolds give walkable planks alongside walls
  with a ladder at one end (E next to a plank steps onto it),
  rooftops have paintable bulkheads and billboards.
- **5 tools**: 1 Tag, 2 Throw-up, 3 Piece, 4 Poster, 5 Sticker.
  Hold F near a wall to paint. Every one is real lettering of the
  writer's name: marker tags, bubble throw-ups, 3D pieces, posters and
  name stickers, three versions of each. Bigger work takes longer and costs more cans.
- **Go-over system**: anyone can paint over anyone. Overlap is measured
  on the wall. Bigger-over-smaller is legit and steals fame. A tag over
  a piece is a cross-out: notoriety, respect loss, beef. Repainting your
  own spot only pays for what is new.
- **Story mode**: 7 chapters, First Tag -> Throwie Season -> Rooftop
  Heaven -> Beef -> Poster Run -> All City -> King Battle.
- **Side missions**: rotating objectives (tags in a district, rooftop
  piece, sticker run, legit go-over...) paying money + cans.
- **Heat**: street and billboard work heats you up. Hit 100, get busted,
  lose your cans. Roofs cool you down.
- **Odd jobs**: under $20 you earn $5 every 10s, so you can always get
  back to a pack of cans.

## Your name
Change `LOCAL_TAG` in `src/types.rs`. Letters A-Z and digits, up to 8.
Rival names are in `BOT_IDENTITIES` in the same file.

## Controls
| Key | Action |
|---|---|
| WASD | move |
| Mouse / Arrow keys | camera |
| Shift | sprint |
| Space | jump (jump off ladder) |
| E | climb ladder / let go / step onto plank |
| 1-5 | tag / throw-up / piece / poster / sticker |
| Hold F | paint / paste / slap |
| B | buy 6 cans ($20) |
| V | buy 6 posters + 20 stickers ($15) |

Fame multipliers: Alley 0.8x, Street 1x, Scaffold 1.6x, Rooftop 1.8x,
Heaven 2.2x, Billboard 3x, times district (Downtown 1.5x).

## Files
- `src/main.rs` - app, window, system order
- `src/types.rs` - components, graffiti kinds, go-over etiquette, collision helpers
- `src/city.rs` - procedural city, walls, ladders, scaffolds, billboards
- `src/player.rs` - 8 spawns, movement, climbing + mantle, camera
- `src/graffiti.rs` - painting, overlap, go-over, fame/respect/beef
- `src/art.rs` - draws the lettering for every graffiti type
- `src/bots.rs` - rival AI (the other 7 slots)
- `src/nav.rs` - street pathfinding for rivals
- `src/missions.rs` - story chapters + side missions, event-driven
- `src/net.rs` - host / join over TCP, host-authoritative paint
- `src/menu.rs` - title screen
- `src/ui.rs` - HUD, leaderboard, feed, mouse lock

## Play online (up to 8)
One person hosts, everyone else joins. Bots fill the empty slots.
```
cargo run --release -- host YOURTAG
cargo run --release -- join HOST_ADDRESS YOURTAG
```
Everyone needs the same copy of the game. The port is TCP 7777
(`host YOURTAG 9000` picks another; joiners use `address:9000`).

- **Same Wi-Fi:** use the host's local address (like 192.168.1.20) and
  allow the game through the host's firewall.
- **Over the internet:** either the host forwards TCP 7777 on their router
  and shares their public address, or everyone joins the same private
  network app (Tailscale, for example) and uses the host's address there.

There is no password or encryption. Only share the address with friends.
The game ends when the host quits. Story progress is per session.


## Auto play (bot testing)

Press **P** (phone: **AUTO**) and the game plays your writer and records a log: walls picked, paints, stuck spots, money, fame and frame rate. On a computer it is saved as `bot-test.log`; on the web use **Copy bot log**. For an unattended run: `all_city_graffiti bot 600`.

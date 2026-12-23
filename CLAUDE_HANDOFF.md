# CLAUDE HANDOFF - ALL CITY

Bevy 0.16 pinned in Cargo.toml. Do not bump Bevy without migrating:
Mesh3d/MeshMaterial3d, TextFont, delta_secs(), ButtonInput<KeyCode>.

## Invariants, do not break
1. spawn_graffiti() in graffiti.rs is the ONLY place graffiti is created,
   and commit_paints() is its only caller. Players, bots and the network
   all push a PaintRecord into PaintQueue. Every machine applies the same
   records in the same order, so walls match. Anything that changes paint
   rules or the city must bump VERSION in net.rs.
2. WallSurface is the paintable unit. UV is metres from wall centre,
   x = wall.right, y = up. Graffiti size is clamped to the wall.
3. Story/side missions only consume GameEvent. Never check paint state
   directly from missions.rs.
4. Player transform origin = feet. Support height / building resolve in
   types.rs assume that. Roofs are walkable because resolve_buildings
   skips AABBs when feet are at roof height.
5. MAX_PLAYERS = 8 everywhere. Bots occupy slots 1-7.

6. Each work is one flat quad with an art.rs texture, LAYER_STEP apart.
   `layer` = go-over order, `depth` = visual offset only.
7. Graffiti.fame is what the work is worth, PaintOutcome.attacker_fame is
   what it paid. Keep them separate or self-repaint farming comes back.
8. NavGrid is built once, after spawn_city. Rebuild it if street-level
   obstacles ever change.
9. art.rs `render` is plain pixels with no Bevy in it and runs on its own
   thread. The version drawn comes from `layer`, so host and clients get
   the same picture without sending images.

## Next steps in priority order
1. Painting minigame: trace-the-outline for throw-ups, fill timing for
   pieces. Quality multiplier into fame. Keep hold-F as fallback.
2. Networking polish: in-game host/join menu, chat, reconnect keeping
   your stats, client-side paint preview, NAT traversal / relay.
3. Bot rooftop pathing: ladder waypoint graph from Climbables so rivals
   contest heavens/billboards, not just street walls.
4. Cops: heat spawns a chaser at street level; rooftops break line of sight.
5. Trains / moving walls, crew walls (adjacent pieces, no overlap = bonus),
   photo mode for fame, persistence of wall state to disk.
6. Sound: can shake, spray loop, slap, paste. Cap types (fat/skinny)
   changing tag width and paint time.

## Known prototype limits
- No physics engine: AABB collision + support height only.
- Camera can clip parapets; no wall text labels in 3D yet.
- Bots stay at ground level. Buy supplies anywhere (B/V).
- Artwork is AlphaToCoverage: it needs MSAA (on by default) for smooth
  edges.
- Online: movement is client-reported (host only limits speed, so a hacked
  client could walk through walls). No password or encryption.

//! The station as a tile grid: walls, floor, doors, the rooms they form, and paths through them.

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

use crate::data::DataError;
use crate::units::AgentId;

/// A tile position. A tile is one metre.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default, Serialize, Deserialize)]
pub struct Pos {
    pub x: u16,
    pub y: u16,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
pub struct RoomId(pub u16);

impl RoomId {
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Tile {
    Vacuum,
    Wall,
    Floor(RoomId),
    Door,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Room {
    pub id: RoomId,
    pub tiles: Vec<Pos>,
    /// The doors that join this room to another, in reading order.
    pub doors: Vec<Pos>,
    pub owner: Option<AgentId>,
    /// The room's connection to the power grid.
    pub powered: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Station {
    pub width: u16,
    pub height: u16,
    /// Row by row, `width × height`.
    pub tiles: Vec<Tile>,
    pub rooms: Vec<Room>,
}

/// Neighbour order for flood fill and paths: up, left, right, down. Fixed, so ties break the same way every run.
const STEPS: [(i32, i32); 4] = [(0, -1), (-1, 0), (1, 0), (0, 1)];

fn bad(message: String) -> DataError {
    DataError::Invalid { file: "scenario", entry: "map".into(), message }
}

impl Station {
    /// '#' wall, '.' floor, 'D' door, ' ' vacuum. Rooms are the connected floor areas, numbered in reading order of their first tile.
    pub fn parse(map: &str) -> Result<Station, DataError> {
        let lines: Vec<&str> = map.lines().collect();
        let height = lines.len();
        let width = lines.iter().map(|l| l.chars().count()).max().unwrap_or(0);
        if width > u16::MAX as usize || height > u16::MAX as usize {
            return Err(bad("the map is too large".into()));
        }
        // Raw cells first: floor gets its room during the flood fill.
        const FLOOR_UNASSIGNED: Tile = Tile::Floor(RoomId(u16::MAX));
        let mut tiles = vec![Tile::Vacuum; width * height];
        for (y, line) in lines.iter().enumerate() {
            for (x, c) in line.chars().enumerate() {
                tiles[y * width + x] = match c {
                    '#' => Tile::Wall,
                    '.' => FLOOR_UNASSIGNED,
                    'D' => Tile::Door,
                    ' ' => Tile::Vacuum,
                    other => return Err(bad(format!("unknown map character '{other}' at ({x}, {y})"))),
                };
            }
        }
        let mut st = Station { width: width as u16, height: height as u16, tiles, rooms: Vec::new() };

        // Nothing walkable may touch the edge or vacuum: the station must be closed.
        for y in 0..height {
            for x in 0..width {
                let p = Pos { x: x as u16, y: y as u16 };
                if !st.walkable(p) {
                    continue;
                }
                let leaks = STEPS.iter().any(|(dx, dy)| match st.neighbour(p, *dx, *dy) {
                    None => true,
                    Some(q) => st.tile(q) == Tile::Vacuum,
                });
                if leaks {
                    return Err(bad(format!("the station is open to space at ({x}, {y})")));
                }
            }
        }

        // Flood fill the floor into rooms, in reading order.
        for y in 0..height {
            for x in 0..width {
                if st.tiles[y * width + x] != FLOOR_UNASSIGNED {
                    continue;
                }
                if st.rooms.len() >= u16::MAX as usize {
                    return Err(bad("too many rooms".into()));
                }
                let id = RoomId(st.rooms.len() as u16);
                let mut room_tiles = Vec::new();
                let mut queue = VecDeque::from([Pos { x: x as u16, y: y as u16 }]);
                st.tiles[y * width + x] = Tile::Floor(id);
                while let Some(p) = queue.pop_front() {
                    room_tiles.push(p);
                    for (dx, dy) in STEPS {
                        if let Some(q) = st.neighbour(p, dx, dy) {
                            let i = st.index(q);
                            if st.tiles[i] == FLOOR_UNASSIGNED {
                                st.tiles[i] = Tile::Floor(id);
                                queue.push_back(q);
                            }
                        }
                    }
                }
                room_tiles.sort_by_key(|p| (p.y, p.x));
                st.rooms.push(Room { id, tiles: room_tiles, doors: Vec::new(), owner: None, powered: true });
            }
        }
        if st.rooms.is_empty() {
            return Err(bad("the map has no floor".into()));
        }

        // Every door joins exactly two different rooms.
        for y in 0..height {
            for x in 0..width {
                let p = Pos { x: x as u16, y: y as u16 };
                if st.tile(p) != Tile::Door {
                    continue;
                }
                let mut joined: Vec<RoomId> = Vec::new();
                for (dx, dy) in STEPS {
                    match st.neighbour(p, dx, dy).map(|q| st.tile(q)) {
                        Some(Tile::Floor(r)) => joined.push(r),
                        Some(Tile::Door) => return Err(bad(format!("the door at ({x}, {y}) touches another door"))),
                        _ => {}
                    }
                }
                joined.sort();
                joined.dedup();
                if joined.len() != 2 {
                    return Err(bad(format!("the door at ({x}, {y}) does not join exactly two different rooms")));
                }
                for r in joined {
                    st.rooms[r.index()].doors.push(p);
                }
            }
        }
        Ok(st)
    }

    fn index(&self, p: Pos) -> usize {
        p.y as usize * self.width as usize + p.x as usize
    }

    fn neighbour(&self, p: Pos, dx: i32, dy: i32) -> Option<Pos> {
        let (x, y) = (p.x as i32 + dx, p.y as i32 + dy);
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return None;
        }
        Some(Pos { x: x as u16, y: y as u16 })
    }

    /// Vacuum outside the map.
    pub fn tile(&self, p: Pos) -> Tile {
        if p.x >= self.width || p.y >= self.height {
            return Tile::Vacuum;
        }
        self.tiles[self.index(p)]
    }

    /// None on a door, wall or vacuum.
    pub fn room_at(&self, p: Pos) -> Option<RoomId> {
        match self.tile(p) {
            Tile::Floor(r) => Some(r),
            _ => None,
        }
    }

    /// Floor or door.
    pub fn walkable(&self, p: Pos) -> bool {
        matches!(self.tile(p), Tile::Floor(_) | Tile::Door)
    }

    /// Breadth-first search from `from`: per tile, the tile it was reached from, and its distance.
    fn search(&self, from: Pos) -> (Vec<u32>, Vec<Option<Pos>>) {
        let n = self.tiles.len();
        let mut dist = vec![u32::MAX; n];
        let mut parent = vec![None; n];
        if !self.walkable(from) {
            return (dist, parent);
        }
        dist[self.index(from)] = 0;
        let mut queue = VecDeque::from([from]);
        while let Some(p) = queue.pop_front() {
            let d = dist[self.index(p)];
            for (dx, dy) in STEPS {
                if let Some(q) = self.neighbour(p, dx, dy) {
                    let i = self.index(q);
                    if dist[i] == u32::MAX && self.walkable(q) {
                        dist[i] = d + 1;
                        parent[i] = Some(p);
                        queue.push_back(q);
                    }
                }
            }
        }
        (dist, parent)
    }

    /// Path length from `from` to every tile, `u32::MAX` where there is no path. Indexed row by row.
    pub fn distances(&self, from: Pos) -> Vec<u32> {
        self.search(from).0
    }

    /// The path length from `from` to `to` in a table made by [`Station::distances`].
    pub fn distance_in(&self, table: &[u32], to: Pos) -> Option<u32> {
        if to.x >= self.width || to.y >= self.height {
            return None;
        }
        table.get(self.index(to)).copied().filter(|d| *d != u32::MAX)
    }

    /// Shortest path over walkable tiles, 4-connected, excluding `from`, including `to`. None if there is none.
    pub fn path(&self, from: Pos, to: Pos) -> Option<Vec<Pos>> {
        if from == to {
            return Some(Vec::new());
        }
        if !self.walkable(to) {
            return None;
        }
        let (dist, parent) = self.search(from);
        if dist[self.index(to)] == u32::MAX {
            return None;
        }
        let mut path = vec![to];
        let mut at = to;
        while let Some(prev) = parent[self.index(at)] {
            if prev == from {
                break;
            }
            path.push(prev);
            at = prev;
        }
        path.reverse();
        Some(path)
    }

    /// The path cut into legs, each ending on the first tile inside a new room or at `to`.
    pub fn legs(&self, from: Pos, to: Pos) -> Option<Vec<Vec<Pos>>> {
        let path = self.path(from, to)?;
        let mut legs = Vec::new();
        let mut current = Vec::new();
        let mut room = self.room_at(from);
        for p in path {
            current.push(p);
            let here = self.room_at(p);
            if here.is_some() && here != room {
                room = here;
                legs.push(std::mem::take(&mut current));
            }
        }
        if !current.is_empty() {
            legs.push(current);
        }
        Some(legs)
    }
}

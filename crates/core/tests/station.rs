use colony_core::*;

const M: &str = "\
#########
#..#....#
#..D....#
#..#....#
####D####
#.......#
#########";

fn p(x: u16, y: u16) -> Pos {
    Pos { x, y }
}

#[test]
fn rooms_are_found_in_reading_order() {
    let s = Station::parse(M).unwrap();
    assert_eq!(s.rooms.len(), 3);
    assert_eq!(s.rooms.iter().map(|r| r.tiles.len()).collect::<Vec<_>>(), vec![6, 12, 7]);
    assert_eq!(s.room_at(p(1, 1)), Some(RoomId(0)));
    assert_eq!(s.room_at(p(3, 2)), None);
    assert_eq!(s.tile(p(3, 2)), Tile::Door);
    assert_eq!(s.tile(p(0, 0)), Tile::Wall);
    assert_eq!(s.tile(p(50, 50)), Tile::Vacuum);
    assert!(s.rooms.iter().all(|r| r.powered && r.owner.is_none()));
}

#[test]
fn doors_belong_to_the_rooms_they_join() {
    let s = Station::parse(M).unwrap();
    assert_eq!(s.rooms[0].doors, vec![p(3, 2)]);
    assert_eq!(s.rooms[1].doors, vec![p(3, 2), p(4, 4)]);
    assert_eq!(s.rooms[2].doors, vec![p(4, 4)]);
}

#[test]
fn path_is_shortest_and_goes_through_doors() {
    let s = Station::parse(M).unwrap();
    let path = s.path(p(1, 1), p(7, 5)).unwrap();
    // Ruling: the plan said 12; the Manhattan distances (1,1)→(3,2)→(4,4)→(7,5) add up to 3 + 3 + 4 = 10.
    assert_eq!(path.len(), 10);
    assert!(path.contains(&p(3, 2)) && path.contains(&p(4, 4)));
    assert_eq!(*path.last().unwrap(), p(7, 5));
    assert!(!path.contains(&p(1, 1)));
    for w in path.windows(2) {
        assert_eq!(w[0].x.abs_diff(w[1].x) + w[0].y.abs_diff(w[1].y), 1);
    }
    assert_eq!(s.path(p(1, 1), p(1, 1)), Some(vec![]));
    assert_eq!(s.path(p(1, 1), p(0, 0)), None, "a wall is not walkable");
}

#[test]
fn legs_end_where_a_new_room_begins() {
    let s = Station::parse(M).unwrap();
    let legs = s.legs(p(1, 1), p(7, 5)).unwrap();
    assert_eq!(legs.len(), 3);
    assert_eq!(*legs[0].last().unwrap(), p(4, 2));
    assert_eq!(*legs[1].last().unwrap(), p(4, 5));
    assert_eq!(*legs[2].last().unwrap(), p(7, 5));
    assert_eq!(legs.concat(), s.path(p(1, 1), p(7, 5)).unwrap());
    assert_eq!(s.legs(p(1, 1), p(1, 1)), Some(vec![]));
    assert_eq!(s.legs(p(1, 1), p(2, 3)).unwrap().len(), 1);
}

#[test]
fn no_path_into_a_sealed_room() {
    let sealed = M.replace("#..D....#", "#..#....#");
    let s = Station::parse(&sealed).unwrap();
    assert_eq!(s.path(p(1, 1), p(5, 1)), None);
    assert_eq!(s.legs(p(1, 1), p(5, 1)), None);
}

#[test]
fn a_leaking_map_is_rejected_with_its_position() {
    match Station::parse("#.#\n###") {
        Err(DataError::Invalid { file, entry, message }) => {
            assert_eq!((file, entry.as_str()), ("scenario", "map"));
            assert!(message.contains("(1, 0)"), "{message}");
        }
        other => panic!("expected Invalid, got {other:?}"),
    }
    // Floor beside a vacuum cell inside the map leaks as well.
    assert!(Station::parse("#####\n#. .#\n#####").is_err());
    // A door that joins a room to a wall only.
    assert!(Station::parse("####\n#.D#\n####").is_err());
    // No floor at all.
    assert!(Station::parse("###\n###").is_err());
}

#[test]
fn an_empty_station_is_valid() {
    let s = Station::default();
    assert_eq!(s.path(p(0, 0), p(0, 0)), Some(vec![]));
    assert!(s.rooms.is_empty());
}

#![forbid(unsafe_code)]

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameNightEntry {
    pub game_id: String,
    pub title: String,
    pub min_players: u8,
    pub max_players: u8,
    pub completed: bool,
}

impl GameNightEntry {
    pub fn new(
        game_id: impl Into<String>,
        title: impl Into<String>,
        min_players: u8,
        max_players: u8,
    ) -> Self {
        Self {
            game_id: game_id.into(),
            title: title.into(),
            min_players,
            max_players,
            completed: false,
        }
    }

    pub fn playable_with(&self, connected_players: u8) -> bool {
        !self.completed
            && connected_players >= self.min_players
            && connected_players <= self.max_players
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameNightSeat {
    P1,
    P2,
    P3,
    P4,
    P5,
    P6,
    P7,
    P8,
}

impl GameNightSeat {
    pub const ALL: [Self; 8] = [
        Self::P1,
        Self::P2,
        Self::P3,
        Self::P4,
        Self::P5,
        Self::P6,
        Self::P7,
        Self::P8,
    ];

    fn index(self) -> usize {
        match self {
            Self::P1 => 0,
            Self::P2 => 1,
            Self::P3 => 2,
            Self::P4 => 3,
            Self::P5 => 4,
            Self::P6 => 5,
            Self::P7 => 6,
            Self::P8 => 7,
        }
    }
}

#[derive(Debug, Clone)]
pub struct GameNightPlaylist {
    entries: Vec<GameNightEntry>,
    current_index: Option<usize>,
    points: [i32; 8],
}

impl GameNightPlaylist {
    pub fn new(entries: Vec<GameNightEntry>) -> Result<Self, String> {
        if entries.is_empty() || entries.len() > 8 {
            return Err("la cola debe contener entre 1 y 8 juegos".to_owned());
        }

        let current_index = entries.iter().position(|entry| !entry.completed);

        Ok(Self {
            entries,
            current_index,
            points: [0; 8],
        })
    }

    pub fn entries(&self) -> &[GameNightEntry] {
        &self.entries
    }

    pub fn current_game(&self) -> Option<&GameNightEntry> {
        self.current_index.and_then(|index| self.entries.get(index))
    }

    pub fn record_round_points(&mut self, seat: GameNightSeat, points: i32) {
        self.points[seat.index()] += points;
    }

    pub fn leaderboard(&self) -> Vec<(GameNightSeat, i32)> {
        let mut result: Vec<_> = GameNightSeat::ALL
            .into_iter()
            .map(|seat| (seat, self.points[seat.index()]))
            .collect();

        result.sort_by(|left, right| {
            right
                .1
                .cmp(&left.1)
                .then_with(|| left.0.index().cmp(&right.0.index()))
        });

        result
    }

    pub fn advance_next(&mut self) -> Option<&GameNightEntry> {
        if let Some(index) = self.current_index {
            self.entries[index].completed = true;

            self.current_index = self
                .entries
                .iter()
                .enumerate()
                .skip(index + 1)
                .find(|(_, entry)| !entry.completed)
                .map(|(next_index, _)| next_index);
        }

        self.current_game()
    }

    pub fn filter_playable_now(&self, connected_players: u8) -> Vec<&GameNightEntry> {
        self.entries
            .iter()
            .filter(|entry| entry.playable_with(connected_players))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn playlist() -> GameNightPlaylist {
        GameNightPlaylist::new(vec![
            GameNightEntry::new("one", "Juego uno", 2, 4),
            GameNightEntry::new("two", "Juego dos", 4, 8),
            GameNightEntry::new("three", "Juego tres", 1, 2),
        ])
        .unwrap()
    }

    #[test]
    fn filters_games_for_connected_group() {
        let playlist = playlist();
        let playable = playlist.filter_playable_now(3);

        assert_eq!(playable.len(), 1);
        assert_eq!(playable[0].game_id, "one");
    }

    #[test]
    fn advances_and_marks_current_game_completed() {
        let mut playlist = playlist();

        assert_eq!(playlist.current_game().unwrap().game_id, "one");
        assert_eq!(playlist.advance_next().unwrap().game_id, "two");
        assert!(playlist.entries()[0].completed);
    }

    #[test]
    fn leaderboard_sorts_points_descending() {
        let mut playlist = playlist();
        playlist.record_round_points(GameNightSeat::P2, 12);
        playlist.record_round_points(GameNightSeat::P1, 20);
        playlist.record_round_points(GameNightSeat::P2, 4);

        let leaderboard = playlist.leaderboard();
        assert_eq!(leaderboard[0], (GameNightSeat::P1, 20));
        assert_eq!(leaderboard[1], (GameNightSeat::P2, 16));
    }
}

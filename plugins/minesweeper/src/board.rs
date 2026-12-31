//! The rules, without storage. A cell is its index, row by row.
use std::hash::{BuildHasher, Hasher, RandomState};

pub struct Level {
    pub id: &'static str,
    pub wide: usize,
    pub high: usize,
    pub mines: usize,
}

pub const LEVELS: [Level; 3] = [
    Level { id: "easy", wide: 9, high: 9, mines: 10 },
    Level { id: "medium", wide: 16, high: 16, mines: 40 },
    Level { id: "hard", wide: 30, high: 16, mines: 99 },
];

impl Level {
    pub fn of(id: &str) -> Option<&'static Level> {
        LEVELS.iter().find(|l| l.id == id)
    }

    pub fn cells(&self) -> usize {
        self.wide * self.high
    }

    pub fn around(&self, at: usize) -> impl Iterator<Item = usize> {
        let (wide, high) = (self.wide, self.high);
        let (row, col) = (at / wide, at % wide);
        (row.saturating_sub(1)..=(row + 1).min(high - 1))
            .flat_map(move |r| (col.saturating_sub(1)..=(col + 1).min(wide - 1)).map(move |c| r * wide + c))
            .filter(move |i| *i != at)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Mark {
    Covered,
    Open,
    Flag,
    Boom,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum State {
    New,
    Playing,
    Won,
    Lost,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Move {
    Open,
    Flag,
    Unflag,
    /// Opens what is left around an open number, once as many flags stand around it as it says.
    Around,
}

pub struct Board {
    pub level: &'static Level,
    /// Empty until the first cell is opened.
    pub mines: Vec<bool>,
    pub marks: Vec<Mark>,
    pub state: State,
    /// The number whose press set the mine off: a flag around it was wrong. None when the mine itself was opened.
    pub lost_by: Option<usize>,
}

impl Board {
    pub fn over(&self) -> bool {
        matches!(self.state, State::Won | State::Lost)
    }

    pub fn number(&self, at: usize) -> usize {
        self.level.around(at).filter(|i| self.mines[*i]).count()
    }

    pub fn flags_around(&self, at: usize) -> usize {
        self.level.around(at).filter(|i| self.marks[*i] == Mark::Flag).count()
    }

    /// Mines without a flag. Below 0 when there are too many flags.
    pub fn left(&self) -> i64 {
        self.level.mines as i64 - self.marks.iter().filter(|m| **m == Mark::Flag).count() as i64
    }

    /// False when it changed nothing.
    pub fn play(&mut self, what: Move, at: usize) -> bool {
        if self.over() {
            return false;
        }
        match (what, self.marks[at]) {
            (Move::Open, Mark::Covered) => {
                if self.mines.is_empty() {
                    self.mines = lay(self.level, at, &mut Dice::new());
                }
                self.state = State::Playing;
                self.open(vec![at]);
            }
            (Move::Flag, Mark::Covered) => self.marks[at] = Mark::Flag,
            (Move::Unflag, Mark::Flag) => self.marks[at] = Mark::Covered,
            (Move::Around, Mark::Open) => {
                let rest: Vec<usize> = self.level.around(at).filter(|i| self.marks[*i] == Mark::Covered).collect();
                if rest.is_empty() || self.number(at) != self.flags_around(at) {
                    return false;
                }
                self.open(rest);
                self.lost_by = (self.state == State::Lost).then_some(at);
            }
            _ => return false,
        }
        true
    }

    fn open(&mut self, mut todo: Vec<usize>) {
        while let Some(i) = todo.pop() {
            if self.marks[i] != Mark::Covered {
                continue;
            }
            if self.mines[i] {
                self.marks[i] = Mark::Boom;
                self.state = State::Lost;
                continue;
            }
            self.marks[i] = Mark::Open;
            if self.number(i) == 0 {
                todo.extend(self.level.around(i));
            }
        }
        let open = self.marks.iter().filter(|m| **m == Mark::Open).count();
        if self.state == State::Playing && open + self.level.mines == self.level.cells() {
            self.state = State::Won;
            for (mark, mine) in self.marks.iter_mut().zip(&self.mines) {
                if *mine {
                    *mark = Mark::Flag;
                }
            }
        }
    }

    /// What a person may see, one letter for each cell: `#` covered, `F` flag, `0` to `8` open. After a loss also `*` a mine,
    /// `X` the mine that went off and `W` a flag where no mine was.
    pub fn seen(&self) -> String {
        let lost = self.state == State::Lost;
        let letter = |(i, mark): (usize, &Mark)| match mark {
            Mark::Open => char::from(b'0' + self.number(i) as u8),
            Mark::Boom => 'X',
            Mark::Flag if lost && !self.mines[i] => 'W',
            Mark::Flag => 'F',
            Mark::Covered if lost && self.mines[i] => '*',
            Mark::Covered => '#',
        };
        self.marks.iter().enumerate().map(letter).collect()
    }
}

/// Splitmix64. The standard library gives a new random key for each `RandomState`.
pub struct Dice(u64);

impl Dice {
    pub fn new() -> Self {
        Dice(RandomState::new().build_hasher().finish())
    }

    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) % n as u64) as usize
    }
}

/// Mines anywhere but on the first cell and around it, so that the first click always opens an area.
pub fn lay(level: &Level, first: usize, dice: &mut Dice) -> Vec<bool> {
    let mut free: Vec<usize> = (0..level.cells()).filter(|i| *i != first && !level.around(first).any(|a| a == *i)).collect();
    let mut mines = vec![false; level.cells()];
    for _ in 0..level.mines {
        mines[free.swap_remove(dice.below(free.len()))] = true;
    }
    mines
}

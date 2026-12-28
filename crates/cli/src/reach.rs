//! Whether a left hand can hold keys, so that a script cannot do what a person could not.

/// The letters and numbers a left hand reaches, by column.
const ROWS: [&str; 4] = ["12345", "qwert", "asdfg", "zxcvb"];
/// Under the thumb.
const THUMB: [&str; 2] = ["space", "alt"];
pub const ARROWS: [&str; 4] = ["up", "down", "left", "right"];

#[derive(Debug, Default)]
pub struct Reach {
    down: Vec<String>,
}

impl Reach {
    pub fn is_down(&self, key: &str) -> bool {
        self.down.iter().any(|down| down == key)
    }

    /// Puts a key down, unless no hand could while it holds the rest.
    pub fn press(&mut self, key: &str) -> anyhow::Result<()> {
        if self.is_down(key) {
            return Ok(());
        }
        self.down.push(key.to_owned());
        let held = self.down.iter().map(String::as_str).collect::<Vec<_>>();
        if can_hold(&held) {
            return Ok(());
        }
        let held = held.join(", ");
        self.down.pop();
        anyhow::bail!("no left hand can hold {held} together")
    }

    pub fn lift(&mut self, key: &str) {
        self.down.retain(|down| down != key);
    }

    /// The arrows are for the right hand, which then is not on the trackpad.
    pub fn has_right_hand(&self) -> bool {
        self.down.iter().any(|key| ARROWS.contains(&key.as_str()))
    }
}

/// Whether four fingers and a thumb can hold these keys at once. Arrows are left to the right hand.
pub fn can_hold(keys: &[&str]) -> bool {
    let left = keys.iter().filter(|key| !ARROWS.contains(key));
    let (thumb, fingers): (Vec<&str>, Vec<&str>) = left.partition(|key| THUMB.contains(key));
    let places = fingers.iter().map(|key| column(key));
    let Some(mut columns) = places.collect::<Option<Vec<_>>>() else {
        return false;
    };
    // Fingers do not cross.
    columns.sort_unstable();
    // The hand moves one column over to reach the furthest.
    thumb.len() <= 1 && (0..=1).any(|over| fits(&columns, 1 + over))
}

/// From the edge of the keyboard, where shift and tab are.
fn column(key: &str) -> Option<usize> {
    if ["`", "tab", "shift"].contains(&key) {
        return Some(0);
    }
    let mut letters = key.chars();
    let letter = letters.next().filter(|_| letters.next().is_none())?;
    let place = ROWS.iter().find_map(|row| row.find(letter))?;
    Some(place + 1)
}

/// Whether fingers from `first`, the column of the little one, can hold `columns`, in order. Each
/// reaches the columns beside its own.
fn fits(columns: &[usize], first: usize) -> bool {
    const FINGERS: usize = 4;
    let mut finger = 0;
    columns.iter().all(|column| {
        while finger < FINGERS && (first + finger).abs_diff(*column) > 1 {
            finger += 1;
        }
        finger += 1;
        finger <= FINGERS
    })
}

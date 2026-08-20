use crossterm::event::{
    Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseEvent, MouseEventKind,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motion {
    Left,
    Right,
    Up,
    Down,
    Top,
    Bottom,
    LineStart,
    FirstNonBlank,
    LineEnd,
    WordFwd,
    WordBack,
    WordEnd,
    PageUp,
    PageDown,
    HalfPageUp,
    HalfPageDown,
    HunkPrev,
    HunkNext,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Quit,
    NextPane,
    PrevPane,
    Move { motion: Motion, count: Option<u32> },
}

/// Maps vim motions and conventional keys onto the same [`Action`] values.
#[derive(Debug, Default)]
pub struct Mapper {
    count: Option<u32>,
    pending: Option<char>,
}

impl Mapper {
    pub fn handle_event(&mut self, event: &Event) -> Option<Action> {
        match event {
            Event::Key(key) => self.handle_key(*key),
            Event::Mouse(mouse) => self.handle_mouse(*mouse),
            _ => None,
        }
    }

    pub fn handle_key(&mut self, key: KeyEvent) -> Option<Action> {
        if key.kind == KeyEventKind::Release {
            return None;
        }

        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);

        match key.code {
            KeyCode::Esc => {
                if self.count.is_some() || self.pending.is_some() {
                    self.reset();
                    return None;
                }
                return Some(Action::Quit);
            }
            KeyCode::Char('c') if ctrl => {
                self.reset();
                return Some(Action::Quit);
            }
            KeyCode::Char('q') if !ctrl => {
                self.reset();
                return Some(Action::Quit);
            }
            KeyCode::Tab => {
                self.reset();
                return Some(Action::NextPane);
            }
            KeyCode::BackTab => {
                self.reset();
                return Some(Action::PrevPane);
            }
            KeyCode::Up if shift => return Some(self.move_action(Motion::PageUp)),
            KeyCode::Down if shift => return Some(self.move_action(Motion::PageDown)),
            KeyCode::Up => return Some(self.move_action(Motion::Up)),
            KeyCode::Down => return Some(self.move_action(Motion::Down)),
            KeyCode::Left => return Some(self.move_action(Motion::Left)),
            KeyCode::Right => return Some(self.move_action(Motion::Right)),
            KeyCode::PageUp => return Some(self.move_action(Motion::PageUp)),
            KeyCode::PageDown => return Some(self.move_action(Motion::PageDown)),
            KeyCode::Char(' ') if !shift => return Some(self.move_action(Motion::PageDown)),
            KeyCode::Home if ctrl => return Some(self.move_action(Motion::Top)),
            KeyCode::End if ctrl => return Some(self.move_action(Motion::Bottom)),
            KeyCode::Home => return Some(self.move_action(Motion::LineStart)),
            KeyCode::End => return Some(self.move_action(Motion::LineEnd)),
            KeyCode::Char('d') if ctrl => return Some(self.move_action(Motion::HalfPageDown)),
            KeyCode::Char('u') if ctrl => return Some(self.move_action(Motion::HalfPageUp)),
            KeyCode::Char('f') if ctrl => return Some(self.move_action(Motion::PageDown)),
            KeyCode::Char('b') if ctrl => return Some(self.move_action(Motion::PageUp)),
            _ => {}
        }

        if ctrl {
            return None;
        }

        let KeyCode::Char(c) = key.code else {
            return None;
        };

        if let Some(pending) = self.pending {
            return self.handle_pending(pending, c);
        }

        if c.is_ascii_digit() {
            if c == '0' && self.count.is_none() {
                return Some(self.move_action(Motion::LineStart));
            }
            self.push_digit(c);
            return None;
        }

        if shift {
            match c.to_ascii_lowercase() {
                'j' => return Some(self.move_action(Motion::PageDown)),
                'k' => return Some(self.move_action(Motion::PageUp)),
                _ => {}
            }
        }

        self.handle_vim_char(c)
    }

    fn handle_mouse(&mut self, mouse: MouseEvent) -> Option<Action> {
        match mouse.kind {
            MouseEventKind::ScrollUp => {
                if self.count.is_none() {
                    self.count = Some(3);
                }
                Some(self.move_action(Motion::Up))
            }
            MouseEventKind::ScrollDown => {
                if self.count.is_none() {
                    self.count = Some(3);
                }
                Some(self.move_action(Motion::Down))
            }
            _ => None,
        }
    }

    fn handle_pending(&mut self, pending: char, c: char) -> Option<Action> {
        self.pending = None;
        let action = match (pending, c) {
            ('g', 'g') => Some(self.move_action(Motion::Top)),
            (']', 'c') => Some(self.move_action(Motion::HunkNext)),
            ('[', 'c') => Some(self.move_action(Motion::HunkPrev)),
            _ => None,
        };
        if action.is_some() {
            return action;
        }
        if c.is_ascii_digit() {
            if c == '0' && self.count.is_none() {
                return Some(self.move_action(Motion::LineStart));
            }
            self.push_digit(c);
            return None;
        }
        self.handle_vim_char(c)
    }

    fn handle_vim_char(&mut self, c: char) -> Option<Action> {
        match c {
            'h' => Some(self.move_action(Motion::Left)),
            'j' => Some(self.move_action(Motion::Down)),
            'k' => Some(self.move_action(Motion::Up)),
            'l' => Some(self.move_action(Motion::Right)),
            'J' => Some(self.move_action(Motion::PageDown)),
            'K' => Some(self.move_action(Motion::PageUp)),
            'w' => Some(self.move_action(Motion::WordFwd)),
            'b' => Some(self.move_action(Motion::WordBack)),
            'e' => Some(self.move_action(Motion::WordEnd)),
            'G' => Some(self.move_action(Motion::Bottom)),
            '^' => Some(self.move_action(Motion::FirstNonBlank)),
            '$' => Some(self.move_action(Motion::LineEnd)),
            'g' => {
                self.pending = Some('g');
                None
            }
            ']' => {
                self.pending = Some(']');
                None
            }
            '[' => {
                self.pending = Some('[');
                None
            }
            _ => None,
        }
    }

    fn move_action(&mut self, motion: Motion) -> Action {
        Action::Move {
            motion,
            count: self.take_count(),
        }
    }

    fn push_digit(&mut self, c: char) {
        let digit = u32::from(c) - u32::from('0');
        self.count = Some(
            self.count
                .unwrap_or(0)
                .saturating_mul(10)
                .saturating_add(digit),
        );
    }

    fn take_count(&mut self) -> Option<u32> {
        self.pending = None;
        self.count.take()
    }

    fn reset(&mut self) {
        self.count = None;
        self.pending = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn press_char(c: char) -> KeyEvent {
        press(KeyCode::Char(c))
    }

    #[test]
    fn arrows_and_hjkl_are_the_same_motion() {
        let mut mapper = Mapper::default();
        assert_eq!(
            mapper.handle_key(press(KeyCode::Down)),
            Some(Action::Move {
                motion: Motion::Down,
                count: None
            })
        );
        assert_eq!(
            mapper.handle_key(press_char('j')),
            Some(Action::Move {
                motion: Motion::Down,
                count: None
            })
        );
    }

    #[test]
    fn count_applies_to_arrows() {
        let mut mapper = Mapper::default();
        assert_eq!(mapper.handle_key(press_char('1')), None);
        assert_eq!(mapper.handle_key(press_char('2')), None);
        assert_eq!(
            mapper.handle_key(press(KeyCode::Down)),
            Some(Action::Move {
                motion: Motion::Down,
                count: Some(12)
            })
        );
    }

    #[test]
    fn gg_and_hunk_sequences() {
        let mut mapper = Mapper::default();
        assert_eq!(mapper.handle_key(press_char('g')), None);
        assert_eq!(
            mapper.handle_key(press_char('g')),
            Some(Action::Move {
                motion: Motion::Top,
                count: None
            })
        );
        assert_eq!(mapper.handle_key(press_char(']')), None);
        assert_eq!(
            mapper.handle_key(press_char('c')),
            Some(Action::Move {
                motion: Motion::HunkNext,
                count: None
            })
        );
    }

    #[test]
    fn zero_is_line_start_unless_a_count_is_pending() {
        let mut mapper = Mapper::default();
        assert_eq!(
            mapper.handle_key(press_char('0')),
            Some(Action::Move {
                motion: Motion::LineStart,
                count: None
            })
        );
        assert_eq!(mapper.handle_key(press_char('1')), None);
        assert_eq!(mapper.handle_key(press_char('0')), None);
        assert_eq!(
            mapper.handle_key(press_char('j')),
            Some(Action::Move {
                motion: Motion::Down,
                count: Some(10)
            })
        );
    }

    #[test]
    fn space_pages_down_but_shift_space_does_nothing() {
        let mut mapper = Mapper::default();
        assert_eq!(
            mapper.handle_key(press(KeyCode::Char(' '))),
            Some(Action::Move {
                motion: Motion::PageDown,
                count: None
            })
        );
        assert_eq!(
            mapper.handle_key(KeyEvent::new(KeyCode::Char(' '), KeyModifiers::SHIFT)),
            None
        );
    }

    #[test]
    fn shift_arrows_and_jk_page() {
        let mut mapper = Mapper::default();
        assert_eq!(
            mapper.handle_key(KeyEvent::new(KeyCode::Up, KeyModifiers::SHIFT)),
            Some(Action::Move {
                motion: Motion::PageUp,
                count: None
            })
        );
        assert_eq!(
            mapper.handle_key(KeyEvent::new(KeyCode::Down, KeyModifiers::SHIFT)),
            Some(Action::Move {
                motion: Motion::PageDown,
                count: None
            })
        );
        assert_eq!(
            mapper.handle_key(press(KeyCode::Up)),
            Some(Action::Move {
                motion: Motion::Up,
                count: None
            })
        );
        assert_eq!(
            mapper.handle_key(press(KeyCode::Down)),
            Some(Action::Move {
                motion: Motion::Down,
                count: None
            })
        );
        assert_eq!(
            mapper.handle_key(press_char('J')),
            Some(Action::Move {
                motion: Motion::PageDown,
                count: None
            })
        );
        assert_eq!(
            mapper.handle_key(KeyEvent::new(KeyCode::Char('j'), KeyModifiers::SHIFT)),
            Some(Action::Move {
                motion: Motion::PageDown,
                count: None
            })
        );
        assert_eq!(
            mapper.handle_key(press_char('K')),
            Some(Action::Move {
                motion: Motion::PageUp,
                count: None
            })
        );
        assert_eq!(
            mapper.handle_key(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::SHIFT)),
            Some(Action::Move {
                motion: Motion::PageUp,
                count: None
            })
        );
        assert_eq!(
            mapper.handle_key(press_char('j')),
            Some(Action::Move {
                motion: Motion::Down,
                count: None
            })
        );
        assert_eq!(
            mapper.handle_key(press_char('k')),
            Some(Action::Move {
                motion: Motion::Up,
                count: None
            })
        );
    }
}

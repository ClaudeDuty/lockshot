//! Which captures of the grid are selected, as in the system's file explorer: a click selects
//! one, Ctrl+click adds or removes one, Shift+click selects the range from the anchor, and
//! Ctrl+Shift+click adds that range. Items are numbered in reading order, day after day.

/// The selection over `len` items.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Selection {
    selected: Vec<bool>,
    /// Where a Shift+click range starts: the last item clicked without Shift.
    anchor: Option<usize>,
    /// The last item clicked: the one whose details the status bar shows.
    focus: Option<usize>,
}

impl Selection {
    pub fn new(len: usize) -> Selection {
        Selection {
            selected: vec![false; len],
            anchor: None,
            focus: None,
        }
    }

    /// A selection over `len` items with `indices` selected and `current` last clicked, as when
    /// the grid is listed again; indices out of range are dropped.
    pub fn restore(len: usize, indices: &[usize], current: Option<usize>) -> Selection {
        let mut selection = Selection::new(len);
        for &index in indices.iter().filter(|&&index| index < len) {
            selection.selected[index] = true;
        }
        let current = current.filter(|&index| index < len);
        selection.anchor = current;
        selection.focus = current;
        selection
    }

    pub fn len(&self) -> usize {
        self.selected.len()
    }

    pub fn is_empty(&self) -> bool {
        self.selected.is_empty()
    }

    /// A left click on item `index`, with the modifiers held.
    pub fn click(&mut self, index: usize, ctrl: bool, shift: bool) {
        if index >= self.len() {
            return;
        }
        match (ctrl, shift) {
            (false, false) => {
                self.clear();
                self.selected[index] = true;
                self.anchor = Some(index);
            }
            (true, false) => {
                self.selected[index] = !self.selected[index];
                self.anchor = Some(index);
            }
            (ctrl, true) => {
                let anchor = *self.anchor.get_or_insert(index);
                if !ctrl {
                    self.selected.iter_mut().for_each(|item| *item = false);
                }
                let (first, last) = (anchor.min(index), anchor.max(index));
                self.selected[first..=last]
                    .iter_mut()
                    .for_each(|item| *item = true);
            }
        }
        self.focus = Some(index);
    }

    /// A right click on item `index`: an item outside the selection becomes the only one, so
    /// the context menu acts on what was clicked; inside it, the selection stays.
    pub fn right_click(&mut self, index: usize) {
        if index >= self.len() {
            return;
        }
        if !self.selected[index] {
            self.click(index, false, false);
        } else {
            self.focus = Some(index);
        }
    }

    /// Ctrl+A.
    pub fn select_all(&mut self) {
        self.selected.iter_mut().for_each(|item| *item = true);
    }

    /// A click on the empty space between the captures.
    pub fn clear(&mut self) {
        self.selected.iter_mut().for_each(|item| *item = false);
        self.anchor = None;
        self.focus = None;
    }

    pub fn is_selected(&self, index: usize) -> bool {
        self.selected.get(index).copied().unwrap_or(false)
    }

    pub fn count(&self) -> usize {
        self.selected.iter().filter(|item| **item).count()
    }

    /// The selected items, in order.
    pub fn indices(&self) -> Vec<usize> {
        (0..self.len()).filter(|&i| self.selected[i]).collect()
    }

    /// The item whose details to show: the last one clicked if it is still selected, else the
    /// first selected one.
    pub fn current(&self) -> Option<usize> {
        self.focus
            .filter(|&i| self.is_selected(i))
            .or_else(|| self.indices().first().copied())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_click_selects_only_that_item() {
        let mut selection = Selection::new(5);
        selection.click(1, false, false);
        selection.click(3, false, false);
        assert_eq!(selection.indices(), [3]);
        assert_eq!(selection.current(), Some(3));
    }

    #[test]
    fn ctrl_click_toggles_one_item() {
        let mut selection = Selection::new(5);
        selection.click(1, false, false);
        selection.click(3, true, false);
        assert_eq!(selection.indices(), [1, 3]);
        selection.click(1, true, false);
        assert_eq!(selection.indices(), [3]);
        assert_eq!(selection.count(), 1);
    }

    #[test]
    fn shift_click_selects_the_range_from_the_anchor() {
        let mut selection = Selection::new(8);
        selection.click(5, false, false);
        selection.click(2, false, true);
        assert_eq!(selection.indices(), [2, 3, 4, 5]);
        // The anchor stays: another Shift+click replaces the range.
        selection.click(7, false, true);
        assert_eq!(selection.indices(), [5, 6, 7]);
        assert_eq!(selection.current(), Some(7));
    }

    #[test]
    fn ctrl_shift_click_adds_a_range() {
        let mut selection = Selection::new(8);
        selection.click(0, false, false);
        selection.click(5, true, false);
        selection.click(7, true, true);
        assert_eq!(selection.indices(), [0, 5, 6, 7]);
    }

    #[test]
    fn shift_click_without_an_anchor_starts_one() {
        let mut selection = Selection::new(4);
        selection.click(2, false, true);
        assert_eq!(selection.indices(), [2]);
        selection.click(0, false, true);
        assert_eq!(selection.indices(), [0, 1, 2]);
    }

    #[test]
    fn right_click_keeps_a_selection_it_falls_in() {
        let mut selection = Selection::new(6);
        selection.click(1, false, false);
        selection.click(3, false, true);
        selection.right_click(2);
        assert_eq!(selection.indices(), [1, 2, 3]);
        assert_eq!(selection.current(), Some(2));
        selection.right_click(5);
        assert_eq!(selection.indices(), [5]);
    }

    #[test]
    fn select_all_and_clear() {
        let mut selection = Selection::new(3);
        selection.select_all();
        assert_eq!(selection.count(), 3);
        assert_eq!(selection.current(), Some(0));
        selection.clear();
        assert_eq!(selection.count(), 0);
        assert_eq!(selection.current(), None);
    }

    #[test]
    fn a_selection_is_restored_after_a_refresh() {
        let mut selection = Selection::restore(5, &[1, 3, 9], Some(3));
        assert_eq!(selection.indices(), [1, 3]);
        assert_eq!(selection.current(), Some(3));
        selection.click(4, false, true);
        assert_eq!(
            selection.indices(),
            [3, 4],
            "the anchor is the restored current item"
        );
        assert_eq!(Selection::restore(2, &[], Some(7)).current(), None);
    }

    #[test]
    fn clicks_outside_the_grid_are_ignored() {
        let mut selection = Selection::new(2);
        selection.click(2, false, false);
        selection.right_click(9);
        assert_eq!(selection.count(), 0);
        assert!(!selection.is_selected(7));
        assert!(Selection::new(0).is_empty());
    }
}

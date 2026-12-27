use vte::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cell {
    ch: u16,
    colors: u8,
    flags: u8
}

pub struct TestTerminal {
    grid: [Cell; 40 * 12],
    index: usize
}

impl TestTerminal {
    fn new() -> TestTerminal {
        TestTerminal { grid: [Cell {ch: 0, colors: 0, flags: 0}; 40 * 12], index: 0 }
    }
}

impl Perform for TestTerminal {
    fn print(&mut self, c: char) {
        self.grid[self.index].ch = c as u16;
        self.index += 1;
        if self.index > 40 * 12 {
            self.index -= 40 * 12
        }
    }

    fn execute(&mut self, _byte: u8) {}

    fn hook(&mut self, _params: &Params, _intermediates: &[u8], _ignore: bool, _action: char) {}

    fn put(&mut self, _byte: u8) {}

    fn unhook(&mut self) {}

    fn osc_dispatch(&mut self, _params: &[&[u8]], _bell_terminated: bool) {}

    fn csi_dispatch(
        &mut self,
        _params: &Params,
        _intermediates: &[u8],
        _ignore: bool,
        _action: char,
    ) {
    }

    fn esc_dispatch(&mut self, _intermediates: &[u8], _ignore: bool, _byte: u8) {}

    fn terminated(&self) -> bool {
        false
    }
}
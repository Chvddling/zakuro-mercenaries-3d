//! reading Resident Evil: The Mercenaries 3D's memory from outside the CPU, mapped pages only

use crate::System;
use zakuro_cpu::Bus;

/// a reader over the game's memory that never faults: an unmapped address reads as none
pub struct Mem<'a>(pub &'a mut System);

impl Mem<'_> {
    pub fn u32(&mut self, addr: u32) -> Option<u32> {
        if addr & 3 != 0 || !self.0.memory.is_readable(addr, 4) {
            return None;
        }
        Some(self.0.memory.peek32(addr))
    }

    pub fn u8(&mut self, addr: u32) -> Option<u8> {
        let word = self.u32(addr & !3)?;
        Some((word >> ((addr & 3) * 8)) as u8)
    }

    pub fn u16(&mut self, addr: u32) -> Option<u16> {
        let word = self.u32(addr & !3)?;
        Some((word >> ((addr & 2) * 8)) as u16)
    }

    pub fn f32(&mut self, addr: u32) -> Option<f32> {
        self.u32(addr).map(f32::from_bits).filter(|value| value.is_finite())
    }

    pub fn vec3(&mut self, addr: u32) -> Option<[f32; 3]> {
        Some([self.f32(addr)?, self.f32(addr + 4)?, self.f32(addr + 8)?])
    }

    /// a pointer into the application heap
    pub fn ptr(&mut self, addr: u32) -> Option<u32> {
        self.u32(addr).filter(|value| (0x0800_0000..0x1000_0000).contains(value))
    }

    /// a pointer into the heap or the linear heap
    pub fn any_ptr(&mut self, addr: u32) -> Option<u32> {
        self.u32(addr).filter(|value| (0x0800_0000..0x1000_0000).contains(value) || (0x1400_0000..0x1C00_0000).contains(value))
    }

    pub fn write_u8(&mut self, addr: u32, value: u8) -> bool {
        if !self.0.memory.is_writable(addr, 1) {
            return false;
        }
        self.0.memory.write8(addr, value);
        true
    }

    /// a NUL ended string of at most max bytes
    pub fn string(&mut self, addr: u32, max: usize) -> Option<String> {
        if !self.0.memory.is_readable(addr, max as u32) {
            return None;
        }
        let mut bytes = vec![0u8; max];
        self.0.memory.read_bytes(addr, &mut bytes);
        let end = bytes.iter().position(|&b| b == 0)?;
        String::from_utf8(bytes[..end].to_vec()).ok()
    }

    /// the class name of an MT Framework object: its vtable's slot 5 is getDTI (`ldr r0, [pc, #n]; bx lr`),
    /// the DTI keeps its name pointer at +4
    pub fn class_name(&mut self, object: u32) -> Option<String> {
        let vtable = self.u32(object)?;
        let get_dti = self.u32(vtable + 5 * 4)?;
        let load = self.u32(get_dti)?;
        if load & 0xFFFF_F000 != 0xE59F_0000 || self.u32(get_dti + 4)? != 0xE12F_FF1E {
            return None;
        }
        let dti = self.u32(get_dti + 8 + (load & 0xFFF))?;
        let name = self.u32(dti + 4)?;
        self.string(name, 64)
    }
}

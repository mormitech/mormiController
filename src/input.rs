//! Reading the controller through SDL.

use crate::core::{Pad, btn};
use sdl3_sys::everything::*;
use std::ptr::null_mut;

pub struct Controller(*mut SDL_Gamepad);

const BUTTONS: [(SDL_GamepadButton, u32); 14] = [
    (SDL_GAMEPAD_BUTTON_SOUTH, btn::A),
    (SDL_GAMEPAD_BUTTON_EAST, btn::B),
    (SDL_GAMEPAD_BUTTON_WEST, btn::X),
    (SDL_GAMEPAD_BUTTON_NORTH, btn::Y),
    (SDL_GAMEPAD_BUTTON_BACK, btn::BACK),
    (SDL_GAMEPAD_BUTTON_START, btn::START),
    (SDL_GAMEPAD_BUTTON_LEFT_STICK, btn::LS),
    (SDL_GAMEPAD_BUTTON_RIGHT_STICK, btn::RS),
    (SDL_GAMEPAD_BUTTON_LEFT_SHOULDER, btn::LB),
    (SDL_GAMEPAD_BUTTON_RIGHT_SHOULDER, btn::RB),
    (SDL_GAMEPAD_BUTTON_DPAD_UP, btn::UP),
    (SDL_GAMEPAD_BUTTON_DPAD_DOWN, btn::DOWN),
    (SDL_GAMEPAD_BUTTON_DPAD_LEFT, btn::LEFT),
    (SDL_GAMEPAD_BUTTON_DPAD_RIGHT, btn::RIGHT),
];

impl Controller {
    pub fn none() -> Self {
        Self(null_mut())
    }

    pub fn connected(&self) -> bool {
        !self.0.is_null()
    }

    pub fn open(&mut self, id: SDL_JoystickID) {
        if self.connected() {
            return; // the first controller is the one in charge
        }
        unsafe {
            self.0 = SDL_OpenGamepad(id);
            SDL_SetGamepadSensorEnabled(self.0, SDL_SENSOR_GYRO, true);
        }
    }

    /// Returns true when it was our controller that went away.
    pub fn removed(&mut self, id: SDL_JoystickID) -> bool {
        unsafe {
            if !self.connected() || SDL_GetGamepadID(self.0) != id {
                return false;
            }
            SDL_CloseGamepad(self.0);
            self.0 = null_mut();
            // another one may have been waiting
            let mut count = 0;
            let ids = SDL_GetGamepads(&mut count);
            for i in 0..count as usize {
                let next = *ids.add(i);
                if next != id {
                    self.open(next);
                }
            }
            SDL_free(ids.cast());
        }
        true
    }

    pub fn describe(&self) -> String {
        if !self.connected() {
            return "no controller".into();
        }
        unsafe {
            let name = SDL_GetGamepadName(self.0);
            let name = if name.is_null() {
                "controller".into()
            } else {
                std::ffi::CStr::from_ptr(name).to_string_lossy().into_owned()
            };
            let gyro = SDL_GamepadHasSensor(self.0, SDL_SENSOR_GYRO);
            format!("{name}{}", if gyro { ", with gyro" } else { "" })
        }
    }

    pub fn read(&self) -> Pad {
        if !self.connected() {
            return Pad::default();
        }
        let axis = |a| unsafe { SDL_GetGamepadAxis(self.0, a) } as f32 / 32767.0;
        let mut gyro = [0f32; 3];
        unsafe { SDL_GetGamepadSensorData(self.0, SDL_SENSOR_GYRO, gyro.as_mut_ptr(), 3) };
        Pad {
            ls: (axis(SDL_GAMEPAD_AXIS_LEFTX), axis(SDL_GAMEPAD_AXIS_LEFTY)),
            rs: (axis(SDL_GAMEPAD_AXIS_RIGHTX), axis(SDL_GAMEPAD_AXIS_RIGHTY)),
            lt: axis(SDL_GAMEPAD_AXIS_LEFT_TRIGGER),
            rt: axis(SDL_GAMEPAD_AXIS_RIGHT_TRIGGER),
            buttons: BUTTONS
                .iter()
                .filter(|(b, _)| unsafe { SDL_GetGamepadButton(self.0, *b) })
                .fold(0, |all, (_, bit)| all | bit),
            gyro: (gyro[0], gyro[1]),
        }
    }
}

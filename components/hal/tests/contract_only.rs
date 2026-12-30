use hal::RobotBody;

// A data-only fixture, independent of simulator and real hardware.
struct Stub {
    state: [f32; 4],
    last: Option<f32>,
}

impl RobotBody for Stub {
    fn sense(&self) -> [f32; 4] {
        self.state
    }
    fn actuate(&mut self, command: f32) {
        self.last = Some(command);
    }
}

#[test]
fn trait_is_available_without_simulator() {
    let mut stub = Stub {
        state: [1.0, 2.0, 3.0, 4.0],
        last: None,
    };
    let body: &mut dyn RobotBody = &mut stub;
    assert_eq!(body.sense(), [1.0, 2.0, 3.0, 4.0]);
    body.actuate(0.25);
    assert_eq!(stub.last, Some(0.25));
}

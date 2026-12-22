use host::{Outlet, Output, Route};

fn outlet(device: &str, pair: u16) -> Outlet {
    let device = device.to_owned();
    Outlet { device, pair }
}

fn output(device: &str, pair: u16, is_default: bool) -> Output {
    Output {
        outlet: outlet(device, pair),
        name: device.to_owned(),
        is_default,
    }
}

#[test]
fn a_route_uses_what_is_connected_and_never_cues_to_the_room() {
    let laptop = output("laptop", 0, true);
    let decks = [output("mixer", 0, false), output("mixer", 1, false)];
    let wanted = Route {
        main: Some(outlet("mixer", 0)),
        headphones: Some(outlet("mixer", 1)),
    };
    let everything = [laptop.clone(), decks[0].clone(), decks[1].clone()];
    assert_eq!(wanted.available(&everything), wanted);
    assert_eq!(wanted.available(&[laptop]), Route::default());

    let same = Route {
        main: None,
        headphones: Some(outlet("laptop", 0)),
    };
    assert_eq!(same.available(&everything).headphones, None);
    let swapped = Route {
        main: Some(outlet("mixer", 0)),
        ..same
    };
    assert_eq!(swapped.available(&everything), swapped);
}

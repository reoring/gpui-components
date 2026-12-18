use std::{cell::Cell, rc::Rc};

use gc_flow::{
    Connection, Edge, EdgeId, Endpoint, ExecutionEngine, ExecutionRun, Flow, Handle, Node, NodeId,
    NodeShape, NodeStatus, Role, RunEvent, RunSession, Socket, Vec2,
};

const RATE: Endpoint = Endpoint {
    node: NodeId(17),
    role: Role::Source,
    key: 0,
};
const FEE: Endpoint = Endpoint {
    node: NodeId(42),
    role: Role::Target,
    key: 0,
};
const WIRE: EdgeId = EdgeId(8);

type Tariff = Flow<usize, &'static str>;

fn tariff(rate: usize, fee: usize) -> Tariff {
    let card = |port: Endpoint, x, data| Node {
        id: port.node,
        shape: NodeShape::Card,
        collapsed: false,
        kind: "Amount".into(),
        parent: None,
        min_size: Vec2::new(40., 40.),
        size: Vec2::new(100., 80.),
        position: Vec2::new(x, 0.),
        handles: vec![Handle {
            socket: Socket(1),
            single: port.role == Role::Target,
            role: port.role,
            key: port.key,
            offset: 0.5,
        }],
        data,
    };
    let wire = Edge {
        id: WIRE,
        connection: Connection {
            source: RATE,
            target: FEE,
        },
        data: "cents",
    };
    Flow::try_new(vec![card(RATE, 0., rate), card(FEE, 150., fee)], vec![wire]).unwrap()
}

// The host chooses how to meter text. The graph supplies the rate, fee and currency.
struct Meter<F> {
    units: F,
    stops: Rc<Cell<usize>>,
}

impl<F: Fn(&str) -> usize> ExecutionEngine<usize, &'static str, str> for Meter<F> {
    fn start(&self, flow: &Tariff, input: &str) -> Box<dyn ExecutionRun> {
        let wire = &flow.edges()[0];
        let rate = flow.node(wire.connection.source.node).unwrap();
        let fee = flow.node(wire.connection.target.node).unwrap();
        let units = (self.units)(input);
        Box::new(Quote {
            wire: wire.id,
            total: rate.data * units + fee.data,
            currency: wire.data,
            stops: self.stops.clone(),
            log: vec![
                RunEvent {
                    step: 0,
                    node: rate.id,
                    status: NodeStatus::Succeeded,
                    detail: format!("{units} units"),
                },
                RunEvent {
                    step: 0,
                    node: fee.id,
                    status: NodeStatus::Running,
                    detail: "Adding fee".into(),
                },
            ],
        })
    }
}

struct Quote {
    wire: EdgeId,
    total: usize,
    currency: &'static str,
    stops: Rc<Cell<usize>>,
    log: Vec<RunEvent>,
}

impl Quote {
    fn finish(&mut self, status: NodeStatus, detail: String) {
        assert!(self.active(), "session drove a terminal run");
        let last = self.log.last().unwrap();
        self.log.push(RunEvent {
            step: last.step + 1,
            node: last.node,
            status,
            detail,
        });
    }
}

impl ExecutionRun for Quote {
    fn advance(&mut self) {
        let detail = format!("{} {}", self.total, self.currency);
        self.finish(NodeStatus::Succeeded, detail);
    }

    fn active(&self) -> bool {
        self.log.last().unwrap().status == NodeStatus::Running
    }

    fn stop(&mut self) {
        self.stops.set(self.stops.get() + 1);
        self.finish(NodeStatus::Cancelled, "Quote cancelled".into());
    }

    fn status(&self, id: NodeId) -> NodeStatus {
        self.log
            .iter()
            .rev()
            .find(|event| event.node == id)
            .map_or(NodeStatus::Idle, |event| event.status)
    }

    fn transferring(&self, id: EdgeId) -> bool {
        self.active() && id == self.wire
    }

    fn summary(&self) -> &str {
        &self.log.last().unwrap().detail
    }

    fn events(&self) -> &[RunEvent] {
        &self.log
    }
}

#[test]
fn replacing_the_engine_stops_the_old_run_before_metering_again() {
    let flow = tariff(3, 5);
    let rev = flow.revision();
    let bytes = Meter {
        units: str::len,
        stops: Rc::default(),
    };
    let words = Meter {
        units: |text: &str| {
            assert_eq!(bytes.stops.get(), 1);
            text.split_whitespace().count()
        },
        stops: Rc::default(),
    };
    let mut session = RunSession::default();
    session.start(&bytes, &flow, "red fox", 4);
    let first = session.current(rev, 4).unwrap();
    assert_eq!(first.events()[0].detail, "7 units");
    assert!(first.transferring(WIRE));

    session.start(&words, &flow, "red fox", 4);
    session.advance(rev, 4);
    session.advance(rev, 4);
    session.stop();
    let run = session.current(rev, 4).unwrap();
    assert!(!run.active());
    assert!(!run.transferring(WIRE));
    assert_eq!(run.summary(), "11 cents");
    assert_eq!(run.events()[0].detail, "2 units");
    assert_eq!(
        run.events().last().unwrap(),
        &RunEvent {
            step: 1,
            node: FEE.node,
            status: NodeStatus::Succeeded,
            detail: "11 cents".into(),
        }
    );
    session.reconcile(rev, 5);
    assert!(session.current(rev, 4).is_none());
    assert_eq!(words.stops.get(), 0);
}

#[test]
fn explicit_stop_retains_completed_work_and_cancellation() {
    let flow = tariff(4, 1);
    let meter = Meter {
        units: str::len,
        stops: Rc::default(),
    };
    let mut session = RunSession::default();
    session.start(&meter, &flow, "abc", 1);
    session.stop();
    session.stop();
    session.advance(flow.revision(), 1);
    let run = session.current(flow.revision(), 1).unwrap();
    assert_eq!(run.status(RATE.node), NodeStatus::Succeeded);
    assert_eq!(run.status(FEE.node), NodeStatus::Cancelled);
    assert_eq!(run.summary(), "Quote cancelled");
    assert!(!run.transferring(WIRE));
    drop(session);
    assert_eq!(meter.stops.get(), 1);
}

#[test]
fn stale_drafts_and_replaced_documents_discard_even_reused_ids() {
    let flow = tariff(4, 1);
    let replacement = tariff(9, 2);
    let meter = Meter {
        units: str::len,
        stops: Rc::default(),
    };
    let mut session = RunSession::default();
    session.start(&meter, &flow, "abc", 1);
    assert!(session.current(flow.revision(), 2).is_none());
    session.advance(flow.revision(), 2);
    assert!(session.current(flow.revision(), 1).is_none());
    assert_eq!(meter.stops.get(), 1);

    session.start(&meter, &flow, "abcd", 2);
    assert!(session.current(replacement.revision(), 2).is_none());
    session.reconcile(replacement.revision(), 2);
    assert!(session.current(flow.revision(), 2).is_none());
    assert_eq!(meter.stops.get(), 2);

    session.start(&meter, &replacement, "abcd", 2);
    drop(session);
    assert_eq!(meter.stops.get(), 3);
}

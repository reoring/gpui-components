use gc_flow::{
    Attachment, Connection, Edge, EdgeId, Endpoint, Flow, FlowError, Handle, History, Node,
    NodeCatalog, NodeId, NodeShape, Role, Socket, Vec2,
};

// A host-defined audio format, with the sample rate as the socket type.
#[derive(Clone, Debug, PartialEq)]
struct Trim {
    decibels: Vec<i16>,
}

fn gain(rate: u32) -> Node<Trim> {
    let port = |role, key, offset| Handle {
        socket: Socket(rate),
        single: role == Role::Target,
        role,
        key,
        offset,
    };
    Node {
        id: NodeId(91),
        kind: format!("audio/gain/{rate}"),
        shape: NodeShape::Card,
        collapsed: false,
        parent: Some(NodeId(90)),
        position: Vec2::new(20., 90.),
        min_size: Vec2::new(100., 60.),
        size: Vec2::new(180., 120.),
        handles: vec![port(Role::Target, 7, 0.4), port(Role::Source, 23, 0.8)],
        data: Trim {
            decibels: vec![-3, -6],
        },
    }
}

fn patch(source: NodeId, target: NodeId) -> Edge<&'static str> {
    Edge {
        id: EdgeId(41),
        connection: Connection {
            source: Endpoint {
                node: source,
                role: Role::Source,
                key: 23,
            },
            target: Endpoint {
                node: target,
                role: Role::Target,
                key: 7,
            },
        },
        data: "stereo",
    }
}

#[test]
fn runtime_card_and_wire_replay_together_even_after_unregistering() {
    let mut catalog = NodeCatalog::default();
    catalog.register(60, gain(48_000)).unwrap();
    let mut first = catalog
        .instantiate(60, NodeId(1), None, Vec2::ZERO)
        .unwrap();
    first.data.decibels[0] = -12;
    let bus = Node {
        id: NodeId(2),
        shape: NodeShape::Group,
        collapsed: false,
        kind: "audio/bus".into(),
        parent: None,
        position: Vec2::new(300., -20.),
        min_size: Vec2::new(100., 60.),
        size: Vec2::new(400., 300.),
        handles: Vec::new(),
        data: Trim { decibels: vec![] },
    };
    let mut flow = Flow::try_new(vec![first, bus], vec![]).unwrap();
    let mut history = History::new(4);
    let base = flow.revision();
    let id = NodeId(3);
    let wire = patch(NodeId(1), id);
    let connection = wire.connection;
    catalog
        .insert(
            &mut history,
            &mut flow,
            base,
            60,
            id,
            Some(NodeId(2)),
            Vec2::new(10., 70.),
            Some(Attachment::New(wire)),
        )
        .unwrap();

    let prototype = catalog.remove(60).unwrap();
    assert_eq!(prototype.parent, Some(NodeId(90)));
    assert_eq!(prototype.data.decibels, [-3, -6]);
    assert_eq!(
        catalog
            .instantiate(60, NodeId(4), None, Vec2::ZERO)
            .unwrap_err(),
        FlowError::InvalidStructure
    );
    assert_eq!(flow.node(NodeId(1)).unwrap().data.decibels, [-12, -6]);
    assert_eq!(flow.world_position(id), Some(Vec2::new(310., 50.)));
    assert_eq!(
        flow.incoming_single(connection.target).unwrap().data,
        "stereo"
    );
    assert!(history.undo(&mut flow));
    assert!(flow.node(id).is_none());
    assert!(flow.edges().is_empty());
    assert!(!history.can_undo());
    assert!(history.redo(&mut flow));
    let restored = flow.node(id).unwrap();
    assert_eq!(restored.kind, "audio/gain/48000");
    assert_eq!(restored.handles, prototype.handles);
    assert_eq!(restored.data, prototype.data);
    assert_eq!(flow.edge(EdgeId(41)).unwrap().connection, connection);
}

#[test]
fn only_valid_cards_claim_keys_and_keys_are_independent_of_kind() {
    let mut catalog = NodeCatalog::default();
    let mut group = gain(48_000);
    group.shape = NodeShape::Group;
    group.handles.clear();
    assert_eq!(catalog.register(9, group), Err(FlowError::InvalidStructure));
    let mut small = gain(48_000);
    small.size.y = 20.;
    assert_eq!(
        catalog.register(9, small),
        Err(FlowError::InvalidGeometry(NodeId(91)))
    );
    let input = patch(NodeId(1), NodeId(91)).connection.target;
    let mut invalid = gain(48_000);
    invalid.handles[0].offset = f32::NAN;
    assert_eq!(
        catalog.register(9, invalid),
        Err(FlowError::InvalidOffset(input))
    );
    let mut repeated = gain(48_000);
    repeated.handles.push(repeated.handles[0]);
    assert_eq!(
        catalog.register(9, repeated),
        Err(FlowError::DuplicateHandle(input))
    );

    catalog.register(9, gain(48_000)).unwrap();
    assert_eq!(
        catalog.register(9, gain(44_100)),
        Err(FlowError::InvalidStructure)
    );
    assert_eq!(catalog.get(9).unwrap().handles[0].socket, Socket(48_000));
    let mut boosted = gain(48_000);
    boosted.data.decibels = vec![6, 6];
    catalog.register(2, boosted).unwrap();
    assert!(catalog.entries().map(|(key, _)| key).eq([9, 2]));
    assert_eq!(catalog.remove(9).unwrap().data.decibels, [-3, -6]);
    assert_eq!(catalog.get(2).unwrap().data.decibels, [6, 6]);
}

#[test]
fn rejected_insertions_preserve_the_document_and_pending_redo() {
    let mut catalog = NodeCatalog::default();
    catalog.register(9, gain(48_000)).unwrap();
    let mut source = gain(44_100);
    source.parent = None;
    let mut flow = Flow::try_new(vec![source], vec![]).unwrap();
    let mut history = History::new(2);
    let stale = flow.revision();
    let id = NodeId(5);
    catalog
        .insert(
            &mut history,
            &mut flow,
            stale,
            9,
            id,
            None,
            Vec2::ZERO,
            None,
        )
        .unwrap();
    assert!(history.undo(&mut flow));
    let base = flow.revision();
    let mut insert = |revision, parent, position, attachment| {
        catalog.insert(
            &mut history,
            &mut flow,
            revision,
            9,
            id,
            parent,
            position,
            attachment,
        )
    };
    assert_eq!(
        insert(stale, None, Vec2::ZERO, None),
        Err(FlowError::StaleRevision)
    );
    assert_eq!(
        insert(base, Some(NodeId(99)), Vec2::ZERO, None),
        Err(FlowError::MissingNode(NodeId(99)))
    );
    assert_eq!(
        insert(base, Some(id), Vec2::ZERO, None),
        Err(FlowError::ParentCycle(id))
    );
    assert_eq!(
        insert(base, None, Vec2::new(f32::INFINITY, 0.), None),
        Err(FlowError::InvalidGeometry(id))
    );
    let wire = patch(NodeId(91), id);
    let connection = wire.connection;
    assert_eq!(
        insert(base, None, Vec2::ZERO, Some(Attachment::New(wire))),
        Err(FlowError::IncompatibleSockets(connection))
    );
    assert_eq!(flow.revision(), base);
    assert!(flow.node(id).is_none());
    assert!(flow.handle(connection.target).is_none());
    assert!(flow.edges().is_empty());
    assert!(history.redo(&mut flow));
    assert_eq!(
        flow.handle(connection.target).unwrap().socket,
        Socket(48_000)
    );
}

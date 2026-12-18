use super::{Card, Document, Editor, Field, Studio};
use gc_flow::{
    Connection, Edge, EdgeId, Endpoint, Handle, Node, NodeId, NodeShape, Role, Socket, Vec2,
};
use gpui_kit::component::input::{InputEvent, TextareaState};
use gpui_kit::{AppContext as _, Context, Hsla, Window, rgb};

const IMAGE: Socket = Socket(1);
const MODEL: Socket = Socket(2);
const CLIP: Socket = Socket(3);
const VAE: Socket = Socket(4);
const AUDIO_VAE: Socket = Socket(5);
const CONDITIONING: Socket = Socket(6);
const LATENT: Socket = Socket(7);
const GUIDER: Socket = Socket(8);
const SIGMAS: Socket = Socket(9);
const SAMPLER: Socket = Socket(10);
const NOISE: Socket = Socket(11);
const AUDIO_LATENT: Socket = Socket(12);
const FRAMES: Socket = Socket(13);
const AUDIO: Socket = Socket(14);
const VIDEO: Socket = Socket(15);

pub(super) fn color(socket: Socket) -> Hsla {
    rgb(match socket {
        IMAGE | FRAMES => 0x63b6f5,
        MODEL => 0xb5a2dc,
        CLIP => 0xffda35,
        VAE | AUDIO_VAE => 0xff7275,
        CONDITIONING => 0xffa537,
        LATENT | AUDIO_LATENT => 0xff9bea,
        GUIDER => 0xeda86c,
        SIGMAS => 0x8bddb4,
        SAMPLER => 0x82d4e8,
        NOISE => 0xc4d2a2,
        AUDIO => 0x72d6c4,
        VIDEO => 0x86a3eb,
        _ => super::MUTED,
    })
    .into()
}

// The starter layout is specified in pane pixels at the opening zoom.
const ZOOM: f32 = 0.81;
fn at(x: f32, y: f32) -> Vec2 {
    Vec2::new(x / ZOOM, y / ZOOM)
}

type Port = (&'static str, Socket);

fn card(
    id: NodeId,
    kind: &str,
    position: Vec2,
    inputs: &[Port],
    outputs: &[Port],
    fields: Vec<Field>,
) -> Node<Card> {
    let rows = inputs.len().max(outputs.len());
    let fields_height: f32 = fields
        .iter()
        .map(|field| match field.editor {
            Editor::Prompt(_) => 86.,
            Editor::Number { .. } | Editor::Choice { .. } => 35.,
        })
        .sum();
    let height = (54. + 25. * rows as f32 + fields_height + 8.).max(160.);
    let mut handles = Vec::with_capacity(inputs.len() + outputs.len());
    for (role, ports) in [(Role::Target, inputs), (Role::Source, outputs)] {
        for (row, &(_, socket)) in ports.iter().enumerate() {
            handles.push(Handle {
                socket,
                single: role == Role::Target,
                role,
                key: row as u32,
                offset: (54. + 25. * row as f32) / height,
            });
        }
    }
    Node {
        id,
        kind: kind.into(),
        shape: NodeShape::Card,
        collapsed: false,
        parent: None,
        position,
        min_size: Vec2::new(300., height),
        size: Vec2::new(302. / ZOOM, height),
        handles,
        data: Card {
            inputs: inputs.iter().map(|p| p.0).collect(),
            outputs: outputs.iter().map(|p| p.0).collect(),
            fields,
        },
    }
}

fn choice(
    cx: &mut Context<Studio>,
    label: &'static str,
    index: usize,
    options: &'static [&'static str],
) -> Field {
    Field {
        label,
        editor: Editor::Choice {
            selected: cx.new(|_| index),
            options,
        },
    }
}

// Value, bounds and step are all in the same fixed-point units.
fn number(
    cx: &mut Context<Studio>,
    label: &'static str,
    value: i32,
    min: i32,
    max: i32,
    step: i32,
    decimals: u8,
) -> Field {
    Field {
        label,
        editor: Editor::Number {
            value: cx.new(|_| value),
            min,
            max,
            step,
            decimals,
        },
    }
}

fn lora(
    id: NodeId,
    position: Vec2,
    preset: usize,
    strength: i32,
    cx: &mut Context<Studio>,
) -> Node<Card> {
    card(
        id,
        "Load LoRA (Model and CLIP)",
        position,
        &[("model", MODEL), ("clip", CLIP)],
        &[("MODEL", MODEL), ("CLIP", CLIP)],
        vec![
            choice(
                cx,
                "lora_name",
                preset,
                &[
                    "Mistlight-v2.safetensors",
                    "SlowDolly-H3.safetensors",
                    "Frost-v1.safetensors",
                ],
            ),
            number(cx, "strength_model", strength, -200, 200, 5, 2),
            number(cx, "strength_clip", 100, -200, 200, 5, 2),
        ],
    )
}

pub(super) fn new_card(
    id: NodeId,
    world: Vec2,
    _: &mut Window,
    cx: &mut Context<Studio>,
) -> Node<Card> {
    lora(id, world, 0, 70, cx)
}

const SCENES: &[&str] = &[
    "Sea stacks",
    "Salt flats",
    "Sandstone",
    "Alpine lake",
    "Blue hour",
    "Prairie",
];
const PROMPTS: [&str; SCENES.len()] = [
    "Track past sea stacks at dusk.\nFoam circles the basalt arches;\ngulls vanish into low cloud.",
    "Wide shot of a pale salt flat.\nA ribbon of rain sweeps east;\nthe sky mirrors in shallow pools.",
    "Glide through a sandstone arch.\nSunlight catches red dust\nabove the canyon floor.",
    "Slow dolly over a glacial lake.\nDawn lights the distant peaks;\nmist drifts through dark pines.",
    "Blue hour above a quiet fjord.\nFollow the ferry lights across\nthe glassy water, wide lens.",
    "Low tracking shot at sunset.\nThe wind parts the tall grass;\na gold ridge rises into view.",
];

pub(super) fn document(index: usize, window: &mut Window, cx: &mut Context<Studio>) -> Document {
    let prompt = cx.new(|cx| {
        TextareaState::new(window, cx)
            .rows(3)
            .default_value(PROMPTS[index])
    });
    cx.subscribe(&prompt, |host, _, event: &InputEvent, cx| {
        if matches!(event, InputEvent::Change) {
            host.changed(cx);
        }
    })
    .detach();

    let mut nodes = Vec::with_capacity(17);
    let mut edges = Vec::with_capacity(23);
    // Declare each card after its producers, in target-port order.
    let mut add = |node: Node<Card>, sources: &[(NodeId, u32)]| {
        assert_eq!(node.data.inputs.len(), sources.len());
        let id = node.id;
        for (row, &(source, key)) in sources.iter().enumerate() {
            edges.push(Edge {
                id: EdgeId(edges.len() as u64 + 1),
                connection: Connection {
                    source: Endpoint {
                        node: source,
                        role: Role::Source,
                        key,
                    },
                    target: Endpoint {
                        node: id,
                        role: Role::Target,
                        key: row as u32,
                    },
                },
                data: (),
            });
        }
        nodes.push(node);
        id
    };

    let image = add(
        card(
            NodeId(1),
            "Load Image",
            at(-350., -60.),
            &[],
            &[("IMAGE", IMAGE)],
            vec![choice(cx, "image", index, SCENES)],
        ),
        &[],
    );
    let model = add(
        card(
            NodeId(2),
            "Load Diffusion Model",
            at(-150., 345.),
            &[],
            &[("MODEL", MODEL)],
            vec![
                choice(
                    cx,
                    "model_name",
                    0,
                    &["Vista-H3-motion.fp16", "Vista-H3-still.fp16"],
                ),
                choice(cx, "weight_dtype", 0, &["default", "fp16", "bf16"]),
            ],
        ),
        &[],
    );
    let clip = add(
        card(
            NodeId(3),
            "Load Text Encoder",
            at(-150., 564.),
            &[],
            &[("CLIP", CLIP)],
            vec![
                choice(
                    cx,
                    "clip_name",
                    0,
                    &["Vista-H3-TextEncoder", "Vista-H3-Compact"],
                ),
                choice(cx, "type", 0, &["video", "image"]),
                choice(cx, "device", 0, &["default", "cpu"]),
            ],
        ),
        &[],
    );
    let vae = add(
        card(
            NodeId(4),
            "Load Video VAE",
            at(-150., 766.),
            &[],
            &[("VAE", VAE)],
            vec![choice(
                cx,
                "vae_name",
                0,
                &["vista_h3_video_vae.fp16", "vista_h3_video_vae.bf16"],
            )],
        ),
        &[],
    );
    let audio_vae = add(
        card(
            NodeId(5),
            "Load Audio VAE",
            at(-150., 930.),
            &[],
            &[("VAE", AUDIO_VAE)],
            vec![choice(
                cx,
                "vae_name",
                0,
                &["vista_h3_audio_vae.fp16", "vista_h3_audio_vae.bf16"],
            )],
        ),
        &[],
    );

    let light = add(
        new_card(NodeId(6), at(222., 243.), window, cx),
        &[(model, 0), (clip, 0)],
    );
    let motion = add(
        lora(NodeId(7), at(584., 243.), 1, 60, cx),
        &[(light, 0), (clip, 0)],
    );
    // The same reference at both ends gives the shot a loop boundary.
    let shot = add(
        card(
            NodeId(8),
            "Vista H3 Image to Video",
            at(222., 505.),
            &[
                ("clip", CLIP),
                ("vae", VAE),
                ("first_frame", IMAGE),
                ("last_frame", IMAGE),
            ],
            &[("positive", CONDITIONING), ("LATENT", LATENT)],
            vec![
                Field {
                    label: "prompt",
                    editor: Editor::Prompt(prompt),
                },
                number(cx, "width", 576, 64, 4096, 16, 0),
                number(cx, "height", 768, 64, 4096, 16, 0),
                number(cx, "length", 362, 2, 960, 2, 0),
            ],
        ),
        &[(clip, 0), (vae, 0), (image, 0), (image, 0)],
    );

    let guider = add(
        card(
            NodeId(9),
            "Basic Guider",
            at(946., 183.),
            &[("model", MODEL), ("conditioning", CONDITIONING)],
            &[("GUIDER", GUIDER)],
            vec![],
        ),
        &[(motion, 0), (shot, 0)],
    );
    let schedule = add(
        card(
            NodeId(10),
            "BasicScheduler",
            at(946., 364.),
            &[("model", MODEL)],
            &[("SIGMAS", SIGMAS)],
            vec![
                choice(cx, "scheduler", 0, &["simple", "karras", "exponential"]),
                number(cx, "steps", 8, 1, 100, 1, 0),
                number(cx, "denoise", 100, 0, 100, 1, 2),
            ],
        ),
        &[(motion, 0)],
    );
    let sampler = add(
        card(
            NodeId(11),
            "KSamplerSelect",
            at(946., 565.),
            &[],
            &[("SAMPLER", SAMPLER)],
            vec![choice(
                cx,
                "sampler_name",
                0,
                &["res_multistep", "euler", "heun"],
            )],
        ),
        &[],
    );
    let noise = add(
        card(
            NodeId(12),
            "RandomNoise",
            at(946., 705.),
            &[],
            &[("NOISE", NOISE)],
            vec![number(
                cx,
                "noise_seed",
                20_261_124 + index as i32,
                0,
                999_999_999,
                1,
                0,
            )],
        ),
        &[],
    );

    let samples = add(
        card(
            NodeId(13),
            "Sample Video and Audio",
            at(1308., 243.),
            &[
                ("noise", NOISE),
                ("guider", GUIDER),
                ("sampler", SAMPLER),
                ("sigmas", SIGMAS),
                ("latent_image", LATENT),
            ],
            &[("video", LATENT), ("audio", AUDIO_LATENT)],
            vec![],
        ),
        &[
            (noise, 0),
            (guider, 0),
            (sampler, 0),
            (schedule, 0),
            (shot, 1),
        ],
    );
    let frames = add(
        card(
            NodeId(14),
            "Decode Video",
            at(1670., 183.),
            &[("samples", LATENT), ("vae", VAE)],
            &[("FRAMES", FRAMES)],
            vec![],
        ),
        &[(samples, 0), (vae, 0)],
    );
    let audio = add(
        card(
            NodeId(15),
            "Decode Audio",
            at(1670., 404.),
            &[("samples", AUDIO_LATENT), ("vae", AUDIO_VAE)],
            &[("AUDIO", AUDIO)],
            vec![],
        ),
        &[(samples, 1), (audio_vae, 0)],
    );
    let video = add(
        card(
            NodeId(16),
            "Assemble Video",
            at(2032., 243.),
            &[("images", FRAMES), ("audio", AUDIO)],
            &[("VIDEO", VIDEO)],
            vec![number(cx, "frame_rate", 24, 1, 120, 1, 0)],
        ),
        &[(frames, 0), (audio, 0)],
    );
    add(
        card(
            NodeId(17),
            "Video Output",
            at(2394., 243.),
            &[("video", VIDEO)],
            &[],
            vec![
                choice(cx, "format", 0, &["mp4", "webm", "mov"]),
                number(cx, "quality", 92, 1, 100, 1, 0),
            ],
        ),
        &[(video, 0)],
    );

    Document::try_new(nodes, edges).expect("valid Studio workflow")
}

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

pub(super) fn socket_name(socket: Socket) -> &'static str {
    match socket {
        IMAGE => "Image",
        MODEL => "Model",
        CLIP => "CLIP",
        VAE => "Video VAE",
        AUDIO_VAE => "Audio VAE",
        CONDITIONING => "Conditioning",
        LATENT => "Video latent",
        GUIDER => "Guider",
        SIGMAS => "Sigmas",
        SAMPLER => "Sampler",
        NOISE => "Noise",
        AUDIO_LATENT => "Audio latent",
        FRAMES => "Frames",
        AUDIO => "Audio",
        VIDEO => "Video",
        _ => "Any",
    }
}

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

/// Discovery only needs metadata. Each insertion builds its own native editors.
pub(super) struct Spec {
    pub name: &'static str,
    pub category: &'static str,
    pub inputs: &'static [Port],
    pub outputs: &'static [Port],
    fields: fn(usize, &mut Window, &mut Context<Studio>) -> Vec<Field>,
}

pub(super) fn create(
    spec: &'static Spec,
    id: NodeId,
    world: Vec2,
    sheet: usize,
    window: &mut Window,
    cx: &mut Context<Studio>,
) -> Node<Card> {
    let scene = sheet % SCENES.len();
    card(spec, id, world, (spec.fields)(scene, window, cx))
}

fn card(spec: &Spec, id: NodeId, position: Vec2, fields: Vec<Field>) -> Node<Card> {
    let (inputs, outputs) = (spec.inputs, spec.outputs);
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
        kind: spec.name.into(),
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

fn lora_fields(cx: &mut Context<Studio>, preset: usize, strength: i32) -> Vec<Field> {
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
    ]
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

const LOAD_IMAGE: Spec = Spec {
    name: "Load Image",
    category: "Loaders",
    inputs: &[],
    outputs: &[("IMAGE", IMAGE)],
    fields: |scene, _, cx| vec![choice(cx, "image", scene, SCENES)],
};

const LOAD_MODEL: Spec = Spec {
    name: "Load Diffusion Model",
    category: "Loaders",
    inputs: &[],
    outputs: &[("MODEL", MODEL)],
    fields: |_, _, cx| {
        vec![
            choice(
                cx,
                "model_name",
                0,
                &["Vista-H3-motion.fp16", "Vista-H3-still.fp16"],
            ),
            choice(cx, "weight_dtype", 0, &["default", "fp16", "bf16"]),
        ]
    },
};

const LOAD_CLIP: Spec = Spec {
    name: "Load Text Encoder",
    category: "Loaders",
    inputs: &[],
    outputs: &[("CLIP", CLIP)],
    fields: |_, _, cx| {
        vec![
            choice(
                cx,
                "clip_name",
                0,
                &["Vista-H3-TextEncoder", "Vista-H3-Compact"],
            ),
            choice(cx, "type", 0, &["video", "image"]),
            choice(cx, "device", 0, &["default", "cpu"]),
        ]
    },
};

const LOAD_VAE: Spec = Spec {
    name: "Load Video VAE",
    category: "Loaders",
    inputs: &[],
    outputs: &[("VAE", VAE)],
    fields: |_, _, cx| {
        vec![choice(
            cx,
            "vae_name",
            0,
            &["vista_h3_video_vae.fp16", "vista_h3_video_vae.bf16"],
        )]
    },
};

const LOAD_AUDIO_VAE: Spec = Spec {
    name: "Load Audio VAE",
    category: "Loaders",
    inputs: &[],
    outputs: &[("VAE", AUDIO_VAE)],
    fields: |_, _, cx| {
        vec![choice(
            cx,
            "vae_name",
            0,
            &["vista_h3_audio_vae.fp16", "vista_h3_audio_vae.bf16"],
        )]
    },
};

const LOAD_LORA: Spec = Spec {
    name: "Load LoRA (Model and CLIP)",
    category: "Loaders",
    inputs: &[("model", MODEL), ("clip", CLIP)],
    outputs: &[("MODEL", MODEL), ("CLIP", CLIP)],
    fields: |_, _, cx| lora_fields(cx, 0, 70),
};

const IMAGE_TO_VIDEO: Spec = Spec {
    name: "Vista H3 Image to Video",
    category: "Conditioning",
    inputs: &[
        ("clip", CLIP),
        ("vae", VAE),
        ("first_frame", IMAGE),
        ("last_frame", IMAGE),
    ],
    outputs: &[("positive", CONDITIONING), ("LATENT", LATENT)],
    fields: |scene, window, cx| {
        let prompt = cx.new(|cx| {
            TextareaState::new(window, cx)
                .rows(3)
                .default_value(PROMPTS[scene])
        });
        cx.subscribe(&prompt, |host, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                host.changed(cx);
            }
        })
        .detach();
        vec![
            Field {
                label: "prompt",
                editor: Editor::Prompt(prompt),
            },
            number(cx, "width", 576, 64, 4096, 16, 0),
            number(cx, "height", 768, 64, 4096, 16, 0),
            number(cx, "length", 362, 2, 960, 2, 0),
        ]
    },
};

const BASIC_GUIDER: Spec = Spec {
    name: "Basic Guider",
    category: "Conditioning",
    inputs: &[("model", MODEL), ("conditioning", CONDITIONING)],
    outputs: &[("GUIDER", GUIDER)],
    fields: |_, _, _| Vec::new(),
};

const SCHEDULER: Spec = Spec {
    name: "BasicScheduler",
    category: "Sampling",
    inputs: &[("model", MODEL)],
    outputs: &[("SIGMAS", SIGMAS)],
    fields: |_, _, cx| {
        vec![
            choice(cx, "scheduler", 0, &["simple", "karras", "exponential"]),
            number(cx, "steps", 8, 1, 100, 1, 0),
            number(cx, "denoise", 100, 0, 100, 1, 2),
        ]
    },
};

const SELECT_SAMPLER: Spec = Spec {
    name: "KSamplerSelect",
    category: "Sampling",
    inputs: &[],
    outputs: &[("SAMPLER", SAMPLER)],
    fields: |_, _, cx| {
        vec![choice(
            cx,
            "sampler_name",
            0,
            &["res_multistep", "euler", "heun"],
        )]
    },
};

const RANDOM_NOISE: Spec = Spec {
    name: "RandomNoise",
    category: "Sampling",
    inputs: &[],
    outputs: &[("NOISE", NOISE)],
    fields: |scene, _, cx| {
        vec![number(
            cx,
            "noise_seed",
            20_261_124 + scene as i32,
            0,
            999_999_999,
            1,
            0,
        )]
    },
};

const SAMPLE: Spec = Spec {
    name: "Sample Video and Audio",
    category: "Sampling",
    inputs: &[
        ("noise", NOISE),
        ("guider", GUIDER),
        ("sampler", SAMPLER),
        ("sigmas", SIGMAS),
        ("latent_image", LATENT),
    ],
    outputs: &[("video", LATENT), ("audio", AUDIO_LATENT)],
    fields: |_, _, _| Vec::new(),
};

const DECODE_VIDEO: Spec = Spec {
    name: "Decode Video",
    category: "Video",
    inputs: &[("samples", LATENT), ("vae", VAE)],
    outputs: &[("FRAMES", FRAMES)],
    fields: |_, _, _| Vec::new(),
};

const DECODE_AUDIO: Spec = Spec {
    name: "Decode Audio",
    category: "Video",
    inputs: &[("samples", AUDIO_LATENT), ("vae", AUDIO_VAE)],
    outputs: &[("AUDIO", AUDIO)],
    fields: |_, _, _| Vec::new(),
};

const ASSEMBLE: Spec = Spec {
    name: "Assemble Video",
    category: "Video",
    inputs: &[("images", FRAMES), ("audio", AUDIO)],
    outputs: &[("VIDEO", VIDEO)],
    fields: |_, _, cx| vec![number(cx, "frame_rate", 24, 1, 120, 1, 0)],
};

const VIDEO_OUTPUT: Spec = Spec {
    name: "Video Output",
    category: "Output",
    inputs: &[("video", VIDEO)],
    outputs: &[],
    fields: |_, _, cx| {
        vec![
            choice(cx, "format", 0, &["mp4", "webm", "mov"]),
            number(cx, "quality", 92, 1, 100, 1, 0),
        ]
    },
};

pub(super) static SPECS: &[Spec] = &[
    LOAD_IMAGE,
    LOAD_MODEL,
    LOAD_CLIP,
    LOAD_VAE,
    LOAD_AUDIO_VAE,
    LOAD_LORA,
    IMAGE_TO_VIDEO,
    BASIC_GUIDER,
    SCHEDULER,
    SELECT_SAMPLER,
    RANDOM_NOISE,
    SAMPLE,
    DECODE_VIDEO,
    DECODE_AUDIO,
    ASSEMBLE,
    VIDEO_OUTPUT,
];

pub(super) fn document(index: usize, window: &mut Window, cx: &mut Context<Studio>) -> Document {
    const MOTION_LORA: Spec = Spec {
        fields: |_, _, cx| lora_fields(cx, 1, 60),
        ..LOAD_LORA
    };

    let mut nodes = Vec::with_capacity(17);
    let mut edges = Vec::with_capacity(23);
    // Declare each card after its producers, in target-port order.
    let mut add = |spec: &'static Spec, id: u64, position, sources: &[(NodeId, u32)]| {
        assert_eq!(spec.inputs.len(), sources.len());
        let id = NodeId(id);
        nodes.push(create(spec, id, position, index, window, cx));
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
        id
    };

    let image = add(&LOAD_IMAGE, 1, at(-350., -60.), &[]);
    let model = add(&LOAD_MODEL, 2, at(-150., 345.), &[]);
    let clip = add(&LOAD_CLIP, 3, at(-150., 564.), &[]);
    let vae = add(&LOAD_VAE, 4, at(-150., 766.), &[]);
    let audio_vae = add(&LOAD_AUDIO_VAE, 5, at(-150., 930.), &[]);
    let light = add(&LOAD_LORA, 6, at(222., 243.), &[(model, 0), (clip, 0)]);
    let motion = add(&MOTION_LORA, 7, at(584., 243.), &[(light, 0), (clip, 0)]);
    // The same reference at both ends gives the shot a loop boundary.
    let shot = add(
        &IMAGE_TO_VIDEO,
        8,
        at(222., 505.),
        &[(clip, 0), (vae, 0), (image, 0), (image, 0)],
    );
    let guider = add(&BASIC_GUIDER, 9, at(946., 183.), &[(motion, 0), (shot, 0)]);
    let schedule = add(&SCHEDULER, 10, at(946., 364.), &[(motion, 0)]);
    let sampler = add(&SELECT_SAMPLER, 11, at(946., 565.), &[]);
    let noise = add(&RANDOM_NOISE, 12, at(946., 705.), &[]);
    let samples = add(
        &SAMPLE,
        13,
        at(1308., 243.),
        &[
            (noise, 0),
            (guider, 0),
            (sampler, 0),
            (schedule, 0),
            (shot, 1),
        ],
    );
    let frames = add(
        &DECODE_VIDEO,
        14,
        at(1670., 183.),
        &[(samples, 0), (vae, 0)],
    );
    let audio = add(
        &DECODE_AUDIO,
        15,
        at(1670., 404.),
        &[(samples, 1), (audio_vae, 0)],
    );
    let video = add(&ASSEMBLE, 16, at(2032., 243.), &[(frames, 0), (audio, 0)]);
    add(&VIDEO_OUTPUT, 17, at(2394., 243.), &[(video, 0)]);

    Document::try_new(nodes, edges).expect("valid Studio workflow")
}

#[cfg(test)]
mod tests {
    use super::{Document, IMAGE_TO_VIDEO, LOAD_IMAGE, card};
    use gc_flow::{Connection, Edge, EdgeId, Endpoint, NodeId, Role, Vec2};

    #[test]
    fn wiring_the_last_frame_leaves_the_first_frame_free() {
        let image = card(&LOAD_IMAGE, NodeId(1), Vec2::ZERO, vec![]);
        let shot = card(&IMAGE_TO_VIDEO, NodeId(2), Vec2::ZERO, vec![]);
        let target = |label| Endpoint {
            node: shot.id,
            role: Role::Target,
            key: shot.data.inputs.iter().position(|&s| s == label).unwrap() as u32,
        };
        let first = target("first_frame");
        let last = target("last_frame");
        let edge = Edge {
            id: EdgeId(1),
            connection: Connection {
                source: Endpoint {
                    node: image.id,
                    role: Role::Source,
                    key: 0,
                },
                target: last,
            },
            data: (),
        };
        let flow = Document::try_new(vec![image, shot], vec![edge]).unwrap();
        assert_eq!(flow.incoming_single(last).unwrap().id, EdgeId(1));
        assert!(flow.incoming_single(first).is_none());
        assert_eq!(
            flow.handle(first).unwrap().socket,
            flow.handle(last).unwrap().socket
        );
    }
}

//! Card previews: a PNG of an entry's first showcase per registered theme and mode,
//! `<theme-id>/<showcase-id>-<light|dark>.png`, rendered off screen by `gpc-render --pack` and
//! reduced to card size by `scripts/build-web.sh`, so the cards show the theme the site is in.
//! The images are drawn at half their pixel size, so they stay sharp on a display of scale 2. A
//! component's image is transparent around the component when it was drawn on the plain stage,
//! so the card's tile shows through; a scene (a dialog over a page) is opaque to its corners.

use std::path::PathBuf;
use std::sync::Arc;

use gc_showcase::gpui_kit::{
    App, ImageCacheProvider as _, Pixels, RenderImage, Resource, SharedString, SharedUri, Size,
    Window, px, retain_all, size,
};

/// Where a host's card previews are.
pub enum Thumbnails {
    /// A directory on disk (the native host).
    Directory(PathBuf),
    /// The checkout's native preview cache, populated as themes are selected.
    Managed(PathBuf),
    /// The URL of a directory, ending in `/` (the browser host; GPUI fetches it with the
    /// platform's HTTP client).
    Url(String),
}

pub(crate) enum Thumbnail {
    Loading,
    Ready(Arc<RenderImage>),
    /// Not found or not decodable; the card says so and where it looked.
    Missing,
}

impl Thumbnails {
    /// The preview's path below the directory or URL.
    pub(crate) fn file(theme: &str, showcase: &str, dark: bool) -> String {
        format!(
            "{theme}/{showcase}-{}.png",
            if dark { "dark" } else { "light" }
        )
    }

    fn resource(&self, file: &str) -> Resource {
        match self {
            Self::Directory(directory) | Self::Managed(directory) => {
                Resource::Path(Arc::from(directory.join(file)))
            }
            Self::Url(base) => Resource::Uri(SharedUri::from(format!("{base}{file}"))),
        }
    }

    /// Use an element-scoped cache per card and variant. When it leaves the grid's visible
    /// band, GPUI cancels its load or releases the decoded pixels and sprite atlas entry.
    pub(crate) fn load(
        &self,
        theme: &str,
        showcase: &str,
        dark: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> Thumbnail {
        let file = Self::file(theme, showcase, dark);
        let resource = self.resource(&file);
        let cache = retain_all(SharedString::from(file)).provide(window, cx);
        match cache.load(&resource, window, cx) {
            None => Thumbnail::Loading,
            Some(Ok(image)) => Thumbnail::Ready(image),
            Some(Err(_)) => Thumbnail::Missing,
        }
    }

    /// The directory or URL, as a missing preview names it.
    pub(crate) fn location(&self) -> String {
        match self {
            Self::Directory(directory) | Self::Managed(directory) => {
                format!("{}/", directory.display())
            }
            Self::Url(base) => base.clone(),
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl crate::Viewer {
    pub(super) fn prepare_previews(&mut self, cx: &mut gc_showcase::gpui_kit::Context<Self>) {
        use gc_showcase::gpui_kit::AppContext as _;
        use gc_showcase::gpui_kit::component::ActiveTheme as _;
        let Thumbnails::Managed(directory) = &self.thumbnails else {
            return;
        };
        let Some(pack) = self.theme_id().map(str::to_owned) else {
            return;
        };
        let dark = cx.theme().is_dark();
        let mut covers = Vec::new();
        let mut files = Vec::new();
        for (ix, entry) in self.library.entries.iter().enumerate() {
            let Some(cover) = self.library.cover(ix) else {
                continue;
            };
            let file = Thumbnails::file(&pack, cover.id, dark);
            if directory.join(&file).is_file() || !self.pending_previews.insert(file.clone()) {
                continue;
            }
            let kind = if entry.is_template() {
                "template"
            } else {
                "component"
            };
            covers.push(format!("{kind}:{}", cover.id));
            files.push(file);
        }
        if files.is_empty() {
            return;
        }
        let directory = directory.clone();
        let mode = if dark { "dark" } else { "light" };
        eprintln!("Generating {} previews for {pack} {mode}", files.len());
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { generate(directory, pack, mode, covers) })
                .await;
            if let Err(err) = result {
                eprintln!("Cannot generate previews: {err}");
            }
            let _ = this.update(cx, |viewer, cx| {
                for file in files {
                    viewer.pending_previews.remove(&file);
                }
                cx.notify();
            });
        })
        .detach();
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn generate(
    directory: PathBuf,
    pack: String,
    mode: &str,
    covers: Vec<String>,
) -> std::io::Result<()> {
    use std::process::Command;
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let renderer = std::env::current_exe()?.with_file_name("gpc-render");
    if !renderer.is_file() {
        let mut build = Command::new("cargo");
        build
            .current_dir(&root)
            .args(["build", "--locked", "-p", "gpc-render"]);
        if !cfg!(debug_assertions) {
            build.arg("--release");
        }
        if !build.status()?.success() {
            return Err(std::io::Error::other("gpc-render build failed"));
        }
    }
    let mut command = if Command::new("python3")
        .args(["-c", "import PIL"])
        .output()
        .is_ok_and(|out| out.status.success())
    {
        Command::new("python3")
    } else {
        let mut uv = Command::new("uv");
        uv.args(["run", "--no-project", "--with", "pillow", "python"]);
        uv
    };
    let status = command
        .arg(root.join("scripts/thumbnails.py"))
        .arg(renderer)
        .arg(directory)
        .arg(pack)
        .arg(mode)
        .args(covers)
        .status()?;
    if !status.success() {
        return Err(std::io::Error::other(format!(
            "thumbnail generation exited with {status}"
        )));
    }
    Ok(())
}

/// The size `image` is drawn at when nothing constrains it: half its pixels.
pub(crate) fn natural_size(image: &RenderImage) -> Size<Pixels> {
    let pixels = image.size(0);
    size(
        px(pixels.width.0 as f32 / 2.),
        px(pixels.height.0 as f32 / 2.),
    )
}

/// `natural` scaled down, never up, to fit `bounds`, keeping its proportions.
pub(crate) fn fit(natural: Size<Pixels>, bounds: Size<Pixels>) -> Size<Pixels> {
    let scale = (bounds.width / natural.width)
        .min(bounds.height / natural.height)
        .min(1.);
    size(natural.width * scale, natural.height * scale)
}

/// Whether the image covers its corners: a scene rather than a component cut out of its stage.
pub(crate) fn is_opaque(image: &RenderImage) -> bool {
    // Frames are BGRA; the first pixel's alpha is its fourth byte.
    image
        .as_bytes(0)
        .and_then(|bytes| bytes.get(3))
        .is_none_or(|&alpha| alpha == u8::MAX)
}

#[cfg(test)]
mod tests {
    use super::{Thumbnails, fit};
    use gc_showcase::gpui_kit::{Resource, px, size};
    use std::path::PathBuf;

    #[test]
    fn previews_are_named_by_theme_showcase_and_mode() {
        let on_disk = Thumbnails::Directory(PathBuf::from("/site/thumbs"));
        match on_disk.resource(&Thumbnails::file("paper", "button-variants", true)) {
            Resource::Path(path) => {
                assert_eq!(
                    &*path,
                    PathBuf::from("/site/thumbs/paper/button-variants-dark.png")
                )
            }
            _ => panic!("a directory gives paths"),
        }
        let on_web = Thumbnails::Url("http://localhost/web/assets/thumbs/".to_owned());
        match on_web.resource(&Thumbnails::file("neutral", "smoke", false)) {
            Resource::Uri(uri) => assert_eq!(
                uri.as_ref(),
                "http://localhost/web/assets/thumbs/neutral/smoke-light.png"
            ),
            _ => panic!("a URL gives URIs"),
        }
    }

    #[test]
    fn fitting_only_shrinks_and_keeps_proportions() {
        let bounds = size(px(300.), px(200.));
        assert_eq!(
            fit(size(px(150.), px(50.)), bounds),
            size(px(150.), px(50.))
        );
        assert_eq!(
            fit(size(px(600.), px(200.)), bounds),
            size(px(300.), px(100.))
        );
        assert_eq!(
            fit(size(px(100.), px(400.)), bounds),
            size(px(50.), px(200.))
        );
    }
}

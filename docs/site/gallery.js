const grid = document.querySelector('.grid');
const statusLine = document.querySelector('#status');
const sections = document.querySelectorAll('[data-section]');
const search = document.querySelector('input[type=search]');
const card = document.querySelector('#card');
const dialog = document.querySelector('dialog');
const modeButton = document.querySelector('#mode');
let mode = localStorage.getItem('mode') || (matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light');
let section = 'templates';
let gallery;

function updateMode() {
  const dark = mode === 'dark';
  document.documentElement.classList.toggle('dark', dark);
  document.querySelector('#demo').href = `demo/?mode=${mode}`;
  modeButton.setAttribute('aria-label', `Switch to ${dark ? 'light' : 'dark'} mode`);
  modeButton.querySelector('use').setAttribute('href', dark ? '#sun' : '#moon');
  for (const img of grid.querySelectorAll('img')) img.src = imagePath(img.dataset.preview);
}

function imagePath(preview) {
  return `site/previews/${preview}-${mode}.png`;
}

function showPreview(item) {
  dialog.querySelector('.toast').textContent = '';
  dialog.querySelector('h2').textContent = item.title;
  dialog.querySelector('img').src = imagePath(item.preview);
  dialog.querySelector('img').alt = `${item.title} in ${mode} mode`;
  dialog.querySelector('#summary').textContent = item.summary;
  dialog.querySelector('code').textContent = item.command + (item.kind === 'component' ? ` --theme ${mode}` : '');
  const [theme, preview] = item.preview.split('/');
  const params = new URLSearchParams({ theme, mode });
  if (item.kind !== 'theme') params.set('preview', preview);
  dialog.querySelector('#try-preview').href = `demo/?${params}`;
  dialog.querySelector('#source').href = `https://github.com/reoring/gpui-components/blob/main/${item.source}`;
  dialog.showModal();
  dialog.scrollTop = 0;
}

document.querySelector('#close').onclick = () => dialog.close();
dialog.addEventListener('click', event => {
  if (event.target !== dialog) return;
  const box = dialog.getBoundingClientRect();
  if (event.clientX < box.left || event.clientX > box.right || event.clientY < box.top || event.clientY > box.bottom) dialog.close();
});

function displayCollection() {
  search.value = '';
  search.placeholder = `Search ${section}…`;
  for (const button of sections) {
    button.setAttribute('aria-pressed', String(section === button.dataset.section));
    button.querySelector('span').textContent = gallery[button.dataset.section].length;
  }
  grid.classList.toggle('framed', section !== 'components');
  grid.replaceChildren();
  for (const item of gallery[section]) {
    const button = card.content.firstElementChild.cloneNode(true);
    const img = button.querySelector('img');
    img.dataset.preview = item.preview;
    img.src = imagePath(item.preview);
    button.querySelector('strong').textContent = item.title;
    const kind = button.querySelector('small');
    if (section === 'templates') kind.textContent = item.kind;
    else kind.remove();
    button.onclick = () => showPreview(item);
    grid.append(button);
  }
  statusLine.textContent = '';
}

function filterCollection() {
  const terms = search.value.toLowerCase().split(/[\s-]+/);
  let matches = 0;
  gallery[section].forEach((item, index) => {
    const text = `${item.title} ${item.kind} ${item.preview.split('/')[1]}`.toLowerCase();
    const match = terms.every(term => text.includes(term));
    grid.children[index].hidden = !match;
    if (match) matches++;
  });
  statusLine.textContent = matches ? '' : `No matching ${section}. Try a different search.`;
}

async function loadGallery() {
  const response = await fetch('site/gallery.json');
  if (!response.ok) throw new Error(`Gallery: HTTP ${response.status}`);
  gallery = await response.json();
  displayCollection();
  for (const button of sections) {
    button.onclick = () => {
      section = button.dataset.section;
      displayCollection();
    };
  }
  search.oninput = filterCollection;
  document.addEventListener('keydown', event => {
    if (event.key === '/' && !dialog.open && document.activeElement !== search && !event.metaKey && !event.ctrlKey && !event.altKey) {
      event.preventDefault();
      search.focus();
    }
  });
}

for (const button of document.querySelectorAll('.command')) {
  const toast = button.closest('dialog, body').querySelector(':scope > .toast');
  let timer;
  button.onclick = async () => {
    const code = button.querySelector('code');
    try {
      await navigator.clipboard.writeText(code.textContent);
      toast.textContent = 'Command copied';
    } catch {
      window.getSelection().selectAllChildren(code);
      toast.textContent = 'Command selected. Copy it with Ctrl+C or ⌘C.';
    }
    clearTimeout(timer);
    timer = setTimeout(() => { toast.textContent = ''; }, 2200);
  };
}

updateMode();
modeButton.onclick = () => {
  mode = mode === 'dark' ? 'light' : 'dark';
  updateMode();
  localStorage.setItem('mode', mode);
};
loadGallery().catch(error => {
  console.error(error);
  statusLine.textContent = 'Could not load the gallery. Reload the page to try again.';
});

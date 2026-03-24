const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const { getCurrentWindow } = window.__TAURI__.window;

let clips = [];
let selectedIndex = 0;

const searchInput = document.getElementById("search");
const clipList = document.getElementById("clip-list");
const emptyState = document.getElementById("empty-state");

async function loadClips() {
    const query = searchInput.value.trim();
    try {
        if (query) {
            clips = await invoke("search_clips", { query });
        } else {
            clips = await invoke("get_clips");
        }
    } catch (e) {
        console.error("Failed to load clips:", e);
        clips = [];
    }
    selectedIndex = 0;
    render();
}

function render() {
    while (clipList.firstChild) {
        clipList.removeChild(clipList.firstChild);
    }

    if (clips.length === 0) {
        emptyState.style.display = "block";
        emptyState.textContent = searchInput.value.trim()
            ? "No matches found."
            : "No clips yet. Copy something!";
        return;
    }

    emptyState.style.display = "none";

    const pinned = clips.filter(c => c.pinned);
    const recent = clips.filter(c => !c.pinned);

    let globalIndex = 0;

    if (pinned.length > 0) {
        clipList.appendChild(createSectionHeader("Pinned"));
        pinned.forEach(clip => {
            clipList.appendChild(createClipItem(clip, globalIndex));
            globalIndex++;
        });
    }

    if (recent.length > 0) {
        clipList.appendChild(createSectionHeader("Recent"));
        recent.forEach(clip => {
            clipList.appendChild(createClipItem(clip, globalIndex));
            globalIndex++;
        });
    }
}

function createSectionHeader(text) {
    const header = document.createElement("li");
    header.className = "section-header";
    header.textContent = text;
    return header;
}

function createClipItem(clip, index) {
    const li = document.createElement("li");
    li.className = "clip-item" + (index === selectedIndex ? " selected" : "");
    li.dataset.id = clip.id;
    li.dataset.index = index;

    if (clip.pinned) {
        const pinSpan = document.createElement("span");
        pinSpan.className = "pin-indicator";
        pinSpan.textContent = "*";
        li.appendChild(pinSpan);
    }

    const preview = clip.content.substring(0, 80).replace(/\n/g, " ");
    const textNode = document.createTextNode(preview);
    li.appendChild(textNode);

    li.addEventListener("click", () => pasteClip(clip.id));
    li.addEventListener("contextmenu", (e) => {
        e.preventDefault();
        togglePin(clip.id);
    });

    return li;
}

async function pasteClip(id) {
    try {
        await invoke("paste_clip", { id });
        await getCurrentWindow().hide();
    } catch (e) {
        console.error("Failed to paste clip:", e);
    }
}

async function togglePin(id) {
    try {
        await invoke("pin_clip", { id });
        await loadClips();
    } catch (e) {
        console.error("Failed to toggle pin:", e);
    }
}

async function deleteClip(id) {
    try {
        await invoke("delete_clip", { id });
        await loadClips();
    } catch (e) {
        console.error("Failed to delete clip:", e);
    }
}

function getOrderedClips() {
    const pinned = clips.filter(c => c.pinned);
    const recent = clips.filter(c => !c.pinned);
    return [...pinned, ...recent];
}

document.addEventListener("keydown", (e) => {
    const ordered = getOrderedClips();

    if (e.key === "ArrowDown") {
        e.preventDefault();
        selectedIndex = Math.min(selectedIndex + 1, ordered.length - 1);
        render();
        scrollToSelected();
    } else if (e.key === "ArrowUp") {
        e.preventDefault();
        selectedIndex = Math.max(selectedIndex - 1, 0);
        render();
        scrollToSelected();
    } else if (e.key === "Enter") {
        e.preventDefault();
        if (ordered[selectedIndex]) {
            pasteClip(ordered[selectedIndex].id);
        }
    } else if (e.key === "Escape") {
        getCurrentWindow().hide();
    } else if (e.key === "Backspace" && !searchInput.value && ordered[selectedIndex]) {
        e.preventDefault();
        deleteClip(ordered[selectedIndex].id);
    } else if (e.key === "p" && e.metaKey) {
        e.preventDefault();
        if (ordered[selectedIndex]) {
            togglePin(ordered[selectedIndex].id);
        }
    }
});

function scrollToSelected() {
    const selected = document.querySelector(".clip-item.selected");
    if (selected) {
        selected.scrollIntoView({ block: "nearest" });
    }
}

let searchTimeout;
searchInput.addEventListener("input", () => {
    clearTimeout(searchTimeout);
    searchTimeout = setTimeout(loadClips, 150);
});

getCurrentWindow().onFocusChanged(({ payload: focused }) => {
    if (focused) {
        searchInput.value = "";
        searchInput.focus();
        loadClips();
    }
});

listen("clip-added", () => {
    if (!searchInput.value.trim()) {
        loadClips();
    }
});

loadClips();

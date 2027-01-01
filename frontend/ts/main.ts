// Starts the Elm app inside the page's #app element, and looks after the one
// thing Elm cannot reach: which theme (light or dark) the page is shown in.
// This lives in a file of its own because the Content-Security-Policy forbids
// inline script.

// <cam-player> must be defined before Elm can create one. Elm sets the
// element's `src` the moment it creates it, and the player only notices that
// if it is already a player by then.
import './cam-player.js';

type ThemeName = 'light' | 'dark';

// elm.js is a plain script that index.html loads before this module. It puts
// the compiled app in a global called `Elm`; this describes the parts of it
// that are used here. The flag is the theme the page starts in. The port
// carries the theme the user picked with the theme button (see Theme.elm).
declare const Elm: {
    Main: {
        init(options: { node: HTMLElement; flags: ThemeName }): {
            ports: {
                themeChosen: {
                    subscribe(listener: (themeName: unknown) => void): void;
                };
            };
        };
    };
};

// The name under which the browser keeps the chosen theme for this site. The
// value is the word `light` or `dark`, and nothing else is ever stored.
const THEME_STORAGE_KEY = 'theme';

function isThemeName(value: unknown): value is ThemeName {
    return value === 'light' || value === 'dark';
}

/** The theme chosen on this device on an earlier visit, if there was one. */
function rememberedTheme(): ThemeName | null {
    // A browser set to keep no site data throws here. The page must still
    // start, so that counts as "nothing remembered".
    try {
        const storedValue = localStorage.getItem(THEME_STORAGE_KEY);
        return isThemeName(storedValue) ? storedValue : null;
    } catch {
        return null;
    }
}

function rememberTheme(themeName: ThemeName): void {
    try {
        localStorage.setItem(THEME_STORAGE_KEY, themeName);
    } catch {
        // The browser keeps no site data. The theme still applies until the
        // page is closed.
    }
}

/** The theme the device itself is set to. */
function deviceTheme(): ThemeName {
    return window.matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light';
}

/** Repaints the page: style.css picks its colours by this attribute. */
function showTheme(themeName: ThemeName): void {
    document.documentElement.setAttribute('data-theme', themeName);
}

const appElement = document.getElementById('app');
if (appElement === null) {
    throw new Error('index.html has no element with the id "app"');
}

// The first visit follows the device. It is not remembered until the user
// presses the theme button, so the page keeps following the device till then.
const startingTheme = rememberedTheme() ?? deviceTheme();
showTheme(startingTheme);

const app = Elm.Main.init({ node: appElement, flags: startingTheme });

app.ports.themeChosen.subscribe((themeName) => {
    if (!isThemeName(themeName)) {
        return;
    }
    showTheme(themeName);
    rememberTheme(themeName);
});

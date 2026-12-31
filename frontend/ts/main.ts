// Starts the Elm app inside the page's #app element. This lives in a file of
// its own because the Content-Security-Policy forbids inline script.

// <cam-player> must be defined before Elm can create one. Elm sets the
// element's `src` the moment it creates it, and the player only notices that
// if it is already a player by then.
import './cam-player.js';

// elm.js is a plain script that index.html loads before this module. It puts
// the compiled app in a global called `Elm`; this describes the one part of
// it that is used here.
declare const Elm: {
    Main: {
        init(options: { node: HTMLElement }): unknown;
    };
};

const appElement = document.getElementById('app');
if (appElement === null) {
    throw new Error('index.html has no element with the id "app"');
}

Elm.Main.init({ node: appElement });

// Starts the Elm app (compiled into elm.js) inside the page's #app element.
// This lives in its own file because the Content-Security-Policy forbids
// inline script.
Elm.Main.init({ node: document.getElementById('app') });

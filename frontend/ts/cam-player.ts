// Defines <cam-player>, the element that shows one camera's live picture.
//
// It is go2rtc's own player with two settings changed, and it tells the page
// how the stream is doing. static/video-rtc.js is vendored unmodified from
// go2rtc tag v1.11.0 (taken out of the alexxit/go2rtc:1.11.0 image, where it
// calls itself VideoRTC v1.6.0). Do not edit it; replace it when the image
// tag in compose.yaml changes.
//
// The player's types are not written by hand. build.sh has the compiler read
// them out of video-rtc.js into video-rtc.d.ts, so if a new go2rtc version
// renames or retypes anything used below, the build fails here.
import { VideoRTC } from './video-rtc.js';

// How the stream is doing. Elm receives these names in a `status` event and
// turns them into its own type (`Viewer.elm`), so the two lists must match.
type Status = 'connecting' | 'playing' | 'lost';

class CamPlayer extends VideoRTC {
    private status: Status | null = null;

    constructor() {
        super();

        // MSE only: the video arrives over one WebSocket, which the app opens
        // for a logged-in session and nobody else. The player's default list
        // starts with WebRTC, which would contact public STUN servers and
        // look for a route to go2rtc that bypasses the app.
        this.mode = 'mse';

        // Picture only. Sound is not part of this version.
        this.media = 'video';
    }

    // The player calls this once, to create its <video> element.
    override oninit(): void {
        super.oninit();
        this.video.addEventListener('playing', () => this.report('playing'));
    }

    // The player calls this to open its WebSocket: at the start, and again
    // every 15 seconds after the connection was lost.
    override onconnect(): boolean {
        const hasStarted = super.onconnect();
        // A retry after a loss is not reported. The status then stays "lost"
        // until a picture is back, instead of flickering on every attempt.
        if (hasStarted && this.status !== 'lost') {
            this.report('connecting');
        }
        return hasStarted;
    }

    // The player calls this when its WebSocket closes. It returns true when
    // the close was not asked for and it is going to reconnect.
    override onclose(): boolean {
        const willReconnect = super.onclose();
        if (willReconnect) {
            // Reported on every failed attempt, not only the first: the page
            // uses each one to ask the server whether the session is over.
            this.report('lost');
        }
        return willReconnect;
    }

    private report(status: Status): void {
        this.status = status;
        this.dispatchEvent(new CustomEvent<Status>('status', { detail: status }));
    }
}

customElements.define('cam-player', CamPlayer);

// Defines <cam-player>, the element that shows one camera's live picture.
//
// It is go2rtc's own player with two settings changed. static/video-rtc.js is
// vendored unmodified from go2rtc tag v1.11.0 (taken out of the
// alexxit/go2rtc:1.11.0 image, where it calls itself VideoRTC v1.6.0). Do not
// edit it; replace it when the image tag in compose.yaml changes.
//
// The player's types are not written by hand. build.sh has the compiler read
// them out of video-rtc.js into video-rtc.d.ts, so if a new go2rtc version
// renames or retypes anything used below, the build fails here.
import { VideoRTC } from './video-rtc.js';

class CamPlayer extends VideoRTC {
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
}

customElements.define('cam-player', CamPlayer);

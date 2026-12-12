// The browser activates a complete update when the last game window closes.
// Never reload a running world or interrupt a save on controllerchange.
(function () {
    'use strict';
    if (!('serviceWorker' in navigator)) return;
    window.addEventListener('load', function () {
        navigator.serviceWorker.register('/sw.js').then(reg => {
            // Chromium may throttle navigation checks. Ask immediately
            // on a controlled visit, then periodically during long sessions.
            const check = () => reg.update().catch(() => {});
            if (navigator.serviceWorker.controller) check();
            setInterval(check, 60000);
        }).catch(error => console.warn('Offline installation unavailable', error));
    });
})();

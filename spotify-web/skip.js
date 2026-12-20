// An ad is silent and played so fast that it is over in a moment. Then the song comes by itself, as after any ad.
(() => {
  const AD = '[data-testadtype="ad-type-ad"], [data-testid="context-item-info-ad-title"], [data-testid="context-item-info-ad-subtitle"]';
  const FASTEST = 16; // browsers refuse more

  // The player is not a part of the page, so it is found when it begins to play.
  const players = new Set();
  const play = HTMLMediaElement.prototype.play;
  HTMLMediaElement.prototype.play = function () {
    players.add(this);
    return play.apply(this, arguments);
  };

  const before = new Map(); // how each player was before the ad
  function look() {
    if (document.querySelector(AD)) {
      for (const player of players) {
        if (player.paused) continue;
        if (!before.has(player)) before.set(player, [player.muted, player.playbackRate]);
        player.muted = true;
        player.playbackRate = FASTEST;
      }
    } else if (before.size) {
      for (const [player, [muted, rate]] of before) [player.muted, player.playbackRate] = [muted, rate];
      before.clear();
    }
  }
  // At once when the page changes. The clock is for a player that begins after the page has.
  new MutationObserver(look).observe(document, { subtree: true, childList: true, attributes: true, attributeFilter: ['data-testid', 'data-testadtype'] });
  setInterval(look, 250);
})();

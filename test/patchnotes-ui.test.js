// Tools › Patch notes: opens Riot's list of patch notes in the app's language (English where Riot has none)
const test = require('node:test');
const assert = require('node:assert/strict');
const { boot, sampleState } = require('./harness');

test("the patch notes card opens Riot's list in the app's language", async () => {
  for (const [lang, url] of [['de', 'https://www.leagueoflegends.com/de-de/news/tags/patch-notes/'], ['hi', 'https://www.leagueoflegends.com/en-us/news/tags/patch-notes/']]) {
    const st = sampleState();
    const app = await boot({ state: { ...st, settings: { ...st.settings, lang } } });
    try {
      await app.click('#navTools');
      assert.ok(app.visible('#toolPatch'));
      await app.click('#toolPatch');
      assert.equal(app.called('open-external').pop().args[0], url);
      assert.deepEqual(app.errors, []);
    } finally {
      app.close();
    }
  }
});

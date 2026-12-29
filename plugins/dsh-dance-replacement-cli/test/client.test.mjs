import assert from 'node:assert/strict'
import test from 'node:test'

test('client view is registered only for relevant on-screen sessions', async (t) => {
  const originalWindow = globalThis.window
  const originalDocument = globalThis.document
  const originalFetch = globalThis.fetch
  t.after(() => {
    if (originalWindow === undefined) delete globalThis.window
    else globalThis.window = originalWindow
    if (originalDocument === undefined) delete globalThis.document
    else globalThis.document = originalDocument
    if (originalFetch === undefined) delete globalThis.fetch
    else globalThis.fetch = originalFetch
  })

  let loaded
  globalThis.window = { __ModuleLoader__: { load(spec) { loaded = spec } } }
  globalThis.document = { baseURI: 'http://127.0.0.1:60177/' }
  const listeners = new Set()
  let currentSession = 'session-1'
  const requestedSessions = []
  globalThis.fetch = async (url) => {
    const sessionId = decodeURIComponent(String(url).split('sessionId=')[1] ?? '')
    requestedSessions.push(sessionId)
    return new Response(JSON.stringify({
      ok: true,
      relevant: sessionId === 'session-1',
      reason: sessionId === 'session-1' ? 'config' : 'none',
    }), { status: 200, headers: { 'content-type': 'application/json' } })
  }

  await import(`../client.js?visibility-test=${Date.now()}`)
  assert.ok(loaded)
  assert.equal(loaded.id, 'dsh-dance-replacement-cli')
  const plugin = loaded.factory((name) => {
    if (name === 'react') return { createElement() {} }
    throw new Error(`unexpected require: ${name}`)
  })
  assert.deepEqual(plugin.inject, ['slots', 'locale'])

  const disposers = []
  let registered = 0
  let targetedSlot
  const ctx = {
    effect(fn) {
      const disposer = fn()
      if (typeof disposer === 'function') disposers.push(disposer)
      return disposer
    },
    locale: {
      register() { return () => {} },
      bind() { return (key) => key },
      subscribe() { return () => {} },
      getSnapshot() { return { active: 'zh', locales: [], revision: 1 } },
    },
    slots: {
      inject(key, callback) {
        targetedSlot = key
        const inner = callback()
        return () => {
          if (typeof inner === 'function') inner()
        }
      },
      register() {
        registered += 1
        return () => { registered -= 1 }
      },
    },
    get(service) {
      if (service !== 'sidebarRight') return undefined
      return {
        mounted: {
          getSnapshot: () => currentSession,
          subscribe(listener) {
            listeners.add(listener)
            return () => { listeners.delete(listener) }
          },
        },
      }
    },
  }

  plugin.apply(ctx)
  await new Promise((resolve) => setTimeout(resolve, 0))
  assert.equal(targetedSlot, 'conversation.view')
  assert.equal(registered, 1)
  assert.deepEqual(requestedSessions, ['session-1'])

  currentSession = 'session-2'
  for (const listener of listeners) listener()
  await new Promise((resolve) => setTimeout(resolve, 0))
  assert.equal(registered, 0)
  assert.deepEqual(requestedSessions, ['session-1', 'session-2'])

  currentSession = 'session-1'
  for (const listener of listeners) listener()
  await new Promise((resolve) => setTimeout(resolve, 0))
  assert.equal(registered, 1)
  assert.deepEqual(requestedSessions, ['session-1', 'session-2', 'session-1'])

  for (const dispose of disposers) dispose()
  assert.equal(registered, 0)
})

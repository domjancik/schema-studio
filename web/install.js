// Installation is always user-initiated. Keep the browser's event out of the
// engine, project data and persistent settings.
;(() => {
  const help = document.querySelector('#installHelp')
  const apple = /iPhone|iPad|iPod/.test(navigator.userAgent) ||
    (navigator.platform === 'MacIntel' && navigator.maxTouchPoints > 1)
  let promptEvent, installed = false
  window.studioInstalled = () => installed || navigator.standalone === true ||
    matchMedia('(display-mode: standalone)').matches

  addEventListener('beforeinstallprompt', event => {
    event.preventDefault()
    promptEvent = event
  })
  addEventListener('appinstalled', () => {
    installed = true
    promptEvent = null
    help.close()
  })
  help.addEventListener('close', () => document.querySelector('#studio').focus())
  window.installStudio = async () => {
    const event = promptEvent
    promptEvent = null
    if (event && !studioInstalled()) {
      try {
        await event.prompt()
        return
      } catch { /* No user activation or the offer expired. Show manual steps. */ }
    }
    const title = document.title
    help.querySelector('h2').textContent = title
    help.querySelector('p').textContent = studioInstalled()
      ? 'Studio is installed. Open it from your device’s app launcher.'
      : apple
        ? 'In Safari, tap Share, then Add to Home Screen. Turn on Open as Web App if shown, then tap Add.'
        : /Android/.test(navigator.userAgent)
          ? 'Open this page in Chrome. In the browser menu, tap Add to Home screen, then Install if available.'
          : 'Use the install icon in the address bar or the Install option in your browser menu. If neither appears, try Chrome or Edge.'
    help.showModal()
  }

  if ('serviceWorker' in navigator && isSecureContext) {
    navigator.serviceWorker.register('./sw.js', { updateViaCache: 'none' })
      .catch(error => console.warn('Studio offline cache unavailable', error))
  }
})()

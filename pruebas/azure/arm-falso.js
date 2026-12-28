// Un Resource Manager mínimo para `probar-azure.sh`. Imita lo que los scripts usan, incluido que un
// cambio tarda en aplicarse y que una revisión puede no arrancar. No es Azure.
const http = require('http');

const repository = 'acrejemplo.azurecr.io/api-ejemplo';
const container = (image) => ({ name: 'app', image, env: [{ name: 'PORT', value: '3000' }] });
const app = {
  tags: { owner: 'equipo' },
  properties: {
    provisioningState: 'Succeeded',
    latestRevisionName: 'rev-1',
    latestReadyRevisionName: 'rev-1',
    template: { revisionSuffix: 'x', containers: [container(`${repository}:sha-v1`), { name: 'proxy', image: 'nginx' }] },
  },
};
const job = { properties: { template: { containers: [{ ...container(`${repository}:sha-v1`), args: ['x'] }] } } };
let revision = 1;
let pending = 0;
let execution = 0;
const log = [];
// Fallos pedidos por la prueba con `/_falla`
const faults = { patch: 0, get: 0, execution: 0 };
const broken_images = new Set();
const plain = (template) => JSON.stringify({ ...template, revisionSuffix: undefined });

const send = (response, status, body) => {
  response.writeHead(status, { 'Content-Type': 'application/json' });
  response.end(body === undefined ? '' : JSON.stringify(body));
};

// El nombre de la imagen decide el desenlace: `-roto` no arranca, `-mala` falla la migración
function patch(body) {
  log.push(body);
  app.tags = body.tags;
  // Como Azure: sin cambios en la plantilla no hay revisión nueva
  if (!body.properties || plain(body.properties.template) === plain(app.properties.template)) return;
  app.properties.template = body.properties.template;
  app.properties.provisioningState = 'InProgress';
  pending = 2;
}

function settle() {
  if (pending === 0 || --pending > 0) return;
  revision += 1;
  const image = app.properties.template.containers[0].image;
  const broken = image.endsWith('-roto') || broken_images.has(image);
  app.properties.latestRevisionName = `rev-${revision}`;
  if (!broken) app.properties.latestReadyRevisionName = `rev-${revision}`;
  app.properties.provisioningState = broken ? 'Failed' : 'Succeeded';
}

http
  .createServer((request, response) => {
    let text = '';
    request.on('data', (chunk) => (text += chunk));
    request.on('end', () => {
      const url = new URL(request.url, 'http://x');
      if (url.pathname === '/_estado') return send(response, 200, { app, job, log });
      if (url.pathname === '/_falla') {
        for (const [key, value] of url.searchParams) {
          if (key === 'modo') app.properties.configuration = { activeRevisionsMode: value };
          else if (key === 'romper') broken_images.add(value);
          else faults[key] = Number(value);
        }
        return send(response, 200);
      }
      if (request.headers.authorization !== 'Bearer token-arm') return send(response, 401, { error: 'sin token' });
      const path = url.pathname.split('/providers/Microsoft.App/')[1] || '';
      const route = `${request.method} ${path}`;
      if (route === 'GET containerApps/api-ejemplo') {
        // Solo falla mientras algo se está aplicando, que es cuando duele
        if (faults.get > 0 && pending > 0) {
          faults.get -= 1;
          return send(response, 500, { error: 'momentáneo' });
        }
        settle();
        return send(response, 200, app);
      }
      if (route === 'PATCH containerApps/api-ejemplo') {
        if (faults.patch > 0) {
          faults.patch -= 1;
          return send(response, 403, { error: 'sin permiso' });
        }
        patch(JSON.parse(text));
        return send(response, 202);
      }
      if (route === 'GET jobs/api-ejemplo-migrate') return send(response, 200, job);
      if (route === 'POST jobs/api-ejemplo-migrate/start') {
        job.started = JSON.parse(text);
        execution = 0;
        return send(response, 200, { name: 'ejecucion-1' });
      }
      if (route === 'GET jobs/api-ejemplo-migrate/executions/ejecucion-1') {
        if (faults.execution > 0) {
          faults.execution -= 1;
          return send(response, 404, { error: 'todavía no' });
        }
        const bad = job.started.containers[0].image.endsWith('-mala');
        const status = ++execution < 2 ? 'Running' : bad ? 'Failed' : 'Succeeded';
        return send(response, 200, { properties: { status } });
      }
      return send(response, 404, { error: route });
    });
  })
  .listen(8080);

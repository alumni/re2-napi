// An npm registry with the packages of a directory. For all others it redirects to npm.

import { execFileSync } from 'node:child_process';
import crypto from 'node:crypto';
import fs from 'node:fs';
import http from 'node:http';
import type { AddressInfo } from 'node:net';
import path from 'node:path';

interface Manifest {
    name: string;
    version: string;
}

export const startRegistry = async (directory: string) => {
    const packages = new Map<
        string,
        { file: string; data: Buffer; manifest: Manifest }
    >();
    for (const file of fs.readdirSync(directory)) {
        if (!file.endsWith('.tgz')) {
            continue;
        }
        // a relative name, because tar takes `C:` for the name of a host
        const manifest: Manifest = JSON.parse(
            execFileSync('tar', ['-xzOf', file, 'package/package.json'], {
                cwd: directory,
                encoding: 'utf8',
            }),
        );
        const data = fs.readFileSync(path.join(directory, file));
        packages.set(manifest.name, { file, data, manifest });
    }

    const server = http.createServer((request, response) => {
        const name = decodeURIComponent(request.url!.slice(1));
        const found = packages.get(name);
        if (found) {
            const { file, data, manifest } = found;
            const { version } = manifest;
            const hash = crypto
                .createHash('sha512')
                .update(data)
                .digest('base64');
            const dist = {
                tarball: `http://${request.headers.host}/-/${file}`,
                integrity: `sha512-${hash}`,
            };
            response.setHeader('content-type', 'application/json');
            response.end(
                JSON.stringify({
                    name,
                    'dist-tags': { latest: version },
                    versions: { [version]: { ...manifest, dist } },
                }),
            );
            return;
        }
        for (const { file, data } of packages.values()) {
            if (request.url === `/-/${file}`) {
                response.end(data);
                return;
            }
        }
        response.writeHead(302, {
            location: `https://registry.npmjs.org${request.url}`,
        });
        response.end();
    });
    await new Promise<void>((resolve) =>
        server.listen(0, '127.0.0.1', resolve),
    );
    return {
        url: `http://127.0.0.1:${(server.address() as AddressInfo).port}/`,
        names: [...packages.keys()],
        close: () => {
            server.close();
            server.closeAllConnections();
        },
    };
};

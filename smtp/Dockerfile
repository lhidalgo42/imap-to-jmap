FROM ghcr.io/hieunc229/mailflare@sha256:5e5195ff08d70f54978f3751a02a14516afcbe986d9779a5eaed5b2fb88c89f8
COPY --chown=65532:65532 smtp /opt/smtp
USER 65532:65532
ENV NODE_PATH=/app/node_modules \
    NODE_ENV=production \
    SMTP_PORT=1465 \
    SMTP_BIND=0.0.0.0 \
    SMTP_RECEIPTS=/data/submission \
    SMTP_CERT=/data/tls/imap.crt \
    SMTP_KEY=/data/tls/imap.key
EXPOSE 1465
HEALTHCHECK --interval=30s --timeout=6s --start-period=10s CMD node -e "const t=require('node:net').connect({host:'127.0.0.1',port:Number(process.env.SMTP_PORT)},()=>{t.destroy();process.exit(0)});t.setTimeout(3000);t.on('error',()=>process.exit(1));t.on('timeout',()=>process.exit(1));"
ENTRYPOINT ["node", "/opt/smtp/server.cjs"]

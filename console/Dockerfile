FROM golang:1.24-alpine AS build
WORKDIR /src
COPY go.mod ./
COPY . .
RUN CGO_ENABLED=0 go build -trimpath -ldflags="-s -w" -o /out/codenow-console . \
 && mkdir -p /out/data

FROM gcr.io/distroless/static-debian12:nonroot
COPY --from=build /out/codenow-console /codenow-console
# distroless "nonroot" is uid 65532; the data volume must be writable by it.
COPY --from=build --chown=65532:65532 /out/data /data
ENV CODENOW_DATA_DIR=/data CODENOW_ADDR=:8080
VOLUME /data
EXPOSE 8080
USER nonroot
ENTRYPOINT ["/codenow-console"]

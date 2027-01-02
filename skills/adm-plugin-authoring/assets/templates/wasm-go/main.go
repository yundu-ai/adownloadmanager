//go:generate go run go.bytecodealliance.org/cmd/wit-bindgen-go generate --world plugin --out internal ./wit

package main

import (
	"strings"
	"unicode"

	"go.bytecodealliance.org/cm"

	"adm-plugin-go/internal/adm/plugin/config"
	"adm-plugin-go/internal/adm/plugin/hooks"
	admlog "adm-plugin-go/internal/adm/plugin/log"
	"adm-plugin-go/internal/adm/plugin/types"
)

func init() {
	hooks.Exports.OnCaptureEnrich = onCaptureEnrich
	hooks.Exports.OnResolveUrl = onResolveURL
	hooks.Exports.BeforeDownload = beforeDownload
	hooks.Exports.AfterDownload = afterDownload
}

func findField(fields cm.List[types.KeyValue], key string) string {
	for _, kv := range fields.Slice() {
		if kv.Key == key {
			return strings.TrimSpace(kv.Value)
		}
	}
	return ""
}

func sanitizeStem(raw string, maxRunes int) string {
	var b strings.Builder
	prevSpace := true
	written := 0

	for _, r := range raw {
		if written >= maxRunes {
			break
		}
		if r < 0x20 || r == 0x7f || strings.ContainsRune(`<>:"/\|?*`, r) || unicode.IsSpace(r) {
			if !prevSpace {
				b.WriteByte(' ')
				prevSpace = true
				written++
			}
			continue
		}
		b.WriteRune(r)
		prevSpace = false
		written++
	}

	return strings.TrimRight(b.String(), " .")
}

func onCaptureEnrich(req types.CaptureRequest) cm.Result[cm.Option[types.CaptureResponse], cm.Option[types.CaptureResponse], string] {
	rawTitle := findField(req.Fields, "title")
	if rawTitle == "" && !req.PageTitle.None() {
		rawTitle = strings.TrimSpace(*req.PageTitle.Some())
	}
	cleanTitle := sanitizeStem(rawTitle, 120)
	if cleanTitle == "" {
		return cm.OK[cm.Result[cm.Option[types.CaptureResponse], cm.Option[types.CaptureResponse], string]](
			cm.None[types.CaptureResponse](),
		)
	}

	ext := "mp4"
	if cfgExt := config.GetString("default_extension"); !cfgExt.None() {
		if v := strings.TrimSpace(*cfgExt.Some()); v != "" {
			ext = v
		}
	}

	cleanAuthor := sanitizeStem(findField(req.Fields, "author"), 64)
	filename := cleanTitle + "." + ext
	if cleanAuthor != "" {
		filename = cleanAuthor + " - " + filename
	}

	admlog.Emit(admlog.LevelInfo, "wasm-go plugin enriched capture filename")

	resp := types.CaptureResponse{
		Filename: cm.Some(filename),
		Title:    cm.Some(cleanTitle),
	}
	return cm.OK[cm.Result[cm.Option[types.CaptureResponse], cm.Option[types.CaptureResponse], string]](
		cm.Some(resp),
	)
}

func onResolveURL(_ types.ResolveUrlRequest) cm.Result[cm.Option[types.ResolveUrlResponse], cm.Option[types.ResolveUrlResponse], string] {
	return cm.OK[cm.Result[cm.Option[types.ResolveUrlResponse], cm.Option[types.ResolveUrlResponse], string]](
		cm.None[types.ResolveUrlResponse](),
	)
}

func beforeDownload(_ types.BeforeDownloadRequest) cm.Result[cm.Option[types.BeforeDownloadResponse], cm.Option[types.BeforeDownloadResponse], string] {
	return cm.OK[cm.Result[cm.Option[types.BeforeDownloadResponse], cm.Option[types.BeforeDownloadResponse], string]](
		cm.None[types.BeforeDownloadResponse](),
	)
}

func afterDownload(_ types.AfterDownloadRequest) cm.Result[cm.Option[types.AfterDownloadResponse], cm.Option[types.AfterDownloadResponse], string] {
	return cm.OK[cm.Result[cm.Option[types.AfterDownloadResponse], cm.Option[types.AfterDownloadResponse], string]](
		cm.None[types.AfterDownloadResponse](),
	)
}

// Required empty main for TinyGo WASI Preview 2 component library build.
func main() {}

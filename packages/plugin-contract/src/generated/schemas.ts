// AUTO-GENERATED from /schemas/plugin/*.schema.json — DO NOT EDIT MANUALLY.
// Run `pnpm run schemas:sync` after changing root schemas/plugin/ files.

export const PLUGIN_SCHEMA_NAMES = [
  "after_download.request.schema.json",
  "after_download.response.schema.json",
  "before_download.request.schema.json",
  "before_download.response.schema.json",
  "capture_enrich.request.schema.json",
  "capture_enrich.response.schema.json",
  "manifest.schema.json",
  "resolve_url.request.schema.json",
  "resolve_url.response.schema.json"
] as const;

export type PluginSchemaName = (typeof PLUGIN_SCHEMA_NAMES)[number];

export const PLUGIN_SCHEMAS: Record<PluginSchemaName, Record<string, unknown>> = {
  "after_download.request.schema.json": {
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "$id": "https://adownloadmanager.ironside.rs/schemas/plugin/after_download.request.schema.json",
  "title": "after_download Request",
  "type": "object",
  "additionalProperties": false,
  "required": [
    "task_id",
    "url",
    "host",
    "filename",
    "output_path"
  ],
  "properties": {
    "task_id": {
      "type": "string",
      "minLength": 1
    },
    "url": {
      "type": "string",
      "minLength": 1
    },
    "host": {
      "type": "string",
      "minLength": 1
    },
    "filename": {
      "type": "string",
      "minLength": 1
    },
    "output_path": {
      "type": "string",
      "minLength": 1
    },
    "category": {
      "type": [
        "string",
        "null"
      ]
    },
    "total_bytes": {
      "type": [
        "integer",
        "null"
      ],
      "minimum": 0
    }
  }
},
  "after_download.response.schema.json": {
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "$id": "https://adownloadmanager.ironside.rs/schemas/plugin/after_download.response.schema.json",
  "title": "after_download Response",
  "type": "object",
  "additionalProperties": false,
  "properties": {
    "notes": {
      "type": [
        "string",
        "null"
      ],
      "maxLength": 512
    },
    "artifacts_created": {
      "type": "array",
      "items": {
        "type": "string",
        "minLength": 1
      }
    }
  }
},
  "before_download.request.schema.json": {
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "$id": "https://adownloadmanager.ironside.rs/schemas/plugin/before_download.request.schema.json",
  "title": "before_download Request",
  "type": "object",
  "additionalProperties": false,
  "required": [
    "task_id",
    "url",
    "host",
    "filename"
  ],
  "properties": {
    "task_id": {
      "type": "string",
      "minLength": 1
    },
    "url": {
      "type": "string",
      "minLength": 1
    },
    "host": {
      "type": "string",
      "minLength": 1
    },
    "filename": {
      "type": "string",
      "minLength": 1
    },
    "category": {
      "type": [
        "string",
        "null"
      ]
    },
    "headers": {
      "type": "object",
      "additionalProperties": {
        "type": "string"
      },
      "default": {}
    }
  }
},
  "before_download.response.schema.json": {
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "$id": "https://adownloadmanager.ironside.rs/schemas/plugin/before_download.response.schema.json",
  "title": "before_download Response",
  "type": "object",
  "additionalProperties": false,
  "properties": {
    "filename": {
      "type": [
        "string",
        "null"
      ],
      "maxLength": 240
    },
    "headers_patch": {
      "type": "object",
      "additionalProperties": {
        "type": "string"
      }
    },
    "remove_headers": {
      "type": "array",
      "items": {
        "type": "string",
        "minLength": 1
      }
    },
    "category": {
      "type": [
        "string",
        "null"
      ],
      "maxLength": 120
    },
    "subdirectory": {
      "type": [
        "string",
        "null"
      ],
      "maxLength": 160
    }
  }
},
  "capture_enrich.request.schema.json": {
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "$id": "https://adownloadmanager.ironside.rs/schemas/plugin/capture_enrich.request.schema.json",
  "title": "on_capture_enrich Request",
  "type": "object",
  "additionalProperties": false,
  "required": [
    "page_url",
    "host"
  ],
  "properties": {
    "page_url": {
      "type": "string",
      "minLength": 1
    },
    "host": {
      "type": "string",
      "minLength": 1
    },
    "page_title": {
      "type": [
        "string",
        "null"
      ]
    },
    "fields": {
      "type": "object",
      "additionalProperties": {
        "type": [
          "string",
          "null"
        ]
      },
      "default": {}
    },
    "raw_snapshots": {
      "type": "object",
      "default": {}
    },
    "media": {
      "type": "array",
      "default": [],
      "items": {
        "type": "object",
        "required": [
          "url"
        ],
        "properties": {
          "url": {
            "type": "string",
            "minLength": 1
          },
          "kind": {
            "type": [
              "string",
              "null"
            ]
          },
          "mime": {
            "type": [
              "string",
              "null"
            ]
          },
          "label": {
            "type": [
              "string",
              "null"
            ]
          },
          "filename": {
            "type": [
              "string",
              "null"
            ]
          },
          "drm_protected": {
            "type": "boolean",
            "default": false
          }
        }
      }
    },
    "subtitles": {
      "type": "array",
      "default": [],
      "items": {
        "type": "object",
        "required": [
          "url"
        ],
        "properties": {
          "url": {
            "type": "string",
            "minLength": 1
          },
          "language": {
            "type": [
              "string",
              "null"
            ]
          },
          "label": {
            "type": [
              "string",
              "null"
            ]
          },
          "format": {
            "type": [
              "string",
              "null"
            ]
          }
        }
      }
    }
  }
},
  "capture_enrich.response.schema.json": {
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "$id": "https://adownloadmanager.ironside.rs/schemas/plugin/capture_enrich.response.schema.json",
  "title": "on_capture_enrich Response",
  "type": "object",
  "additionalProperties": false,
  "properties": {
    "filename": {
      "type": [
        "string",
        "null"
      ],
      "maxLength": 240
    },
    "title": {
      "type": [
        "string",
        "null"
      ],
      "maxLength": 240
    },
    "category": {
      "type": [
        "string",
        "null"
      ],
      "maxLength": 120
    },
    "subdirectory": {
      "type": [
        "string",
        "null"
      ],
      "maxLength": 160
    },
    "tags": {
      "type": "array",
      "items": {
        "type": "string",
        "maxLength": 80
      },
      "maxItems": 32
    },
    "metadata": {
      "type": "object",
      "additionalProperties": {
        "type": "string",
        "maxLength": 512
      }
    },
    "preferred_media_urls": {
      "type": "array",
      "items": {
        "type": "string",
        "minLength": 1
      }
    },
    "exclude_media_urls": {
      "type": "array",
      "items": {
        "type": "string",
        "minLength": 1
      }
    },
    "extra_media": {
      "type": "array",
      "items": {
        "type": "object",
        "additionalProperties": false,
        "required": [
          "url"
        ],
        "properties": {
          "url": {
            "type": "string",
            "minLength": 1
          },
          "kind": {
            "type": [
              "string",
              "null"
            ]
          },
          "mime": {
            "type": [
              "string",
              "null"
            ]
          },
          "label": {
            "type": [
              "string",
              "null"
            ]
          },
          "filename": {
            "type": [
              "string",
              "null"
            ]
          }
        }
      }
    },
    "extra_subtitles": {
      "type": "array",
      "items": {
        "type": "object",
        "additionalProperties": false,
        "required": [
          "url"
        ],
        "properties": {
          "url": {
            "type": "string",
            "minLength": 1
          },
          "language": {
            "type": [
              "string",
              "null"
            ]
          },
          "label": {
            "type": [
              "string",
              "null"
            ]
          },
          "format": {
            "type": [
              "string",
              "null"
            ]
          }
        }
      }
    }
  }
},
  "manifest.schema.json": {
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "$id": "https://adownloadmanager.ironside.rs/schemas/plugin/manifest.schema.json",
  "title": "ADM Plugin Manifest",
  "description": "Manifest schema for an ADM unified plugin package (declarative, JS, TS, or WebAssembly Component Model WIT).",
  "type": "object",
  "additionalProperties": false,
  "required": [
    "schema_version",
    "id",
    "name",
    "version",
    "runtime",
    "capabilities"
  ],
  "properties": {
    "$schema": {
      "type": "string",
      "description": "Optional JSON Schema reference for IDE autocompletion."
    },
    "schema_version": {
      "type": "integer",
      "enum": [
        1,
        2
      ],
      "description": "Manifest specification version (1 = legacy, 2 = microkernel & supply-chain extended)."
    },
    "id": {
      "type": "string",
      "minLength": 3,
      "maxLength": 128,
      "pattern": "^[a-z][a-z0-9-]*(\\.[a-z0-9][a-z0-9-]*)+$",
      "description": "Globally unique dot-separated plugin identifier (e.g. builtin.douyin, community.my-site)."
    },
    "name": {
      "type": "string",
      "minLength": 1,
      "maxLength": 120,
      "description": "Human-readable plugin display name."
    },
    "version": {
      "type": "string",
      "pattern": "^\\d+\\.\\d+\\.\\d+(-[0-9A-Za-z.-]+)?(\\+[0-9A-Za-z.-]+)?$",
      "description": "Semantic version of the plugin package."
    },
    "description": {
      "type": "string",
      "maxLength": 1000,
      "default": ""
    },
    "author": {
      "type": "string",
      "maxLength": 160,
      "default": ""
    },
    "homepage": {
      "type": "string",
      "maxLength": 512
    },
    "runtime": {
      "type": "string",
      "enum": [
        "declarative",
        "js",
        "ts",
        "wasm",
        "sidecar"
      ],
      "description": "Execution runtime: declarative Capture Rule, sandboxed JS/TS (oxc + boa_engine), Wasm Component (wasmtime WIT), or JSON-RPC 2.0 stdio Sidecar."
    },
    "entry": {
      "type": "string",
      "minLength": 1,
      "maxLength": 256,
      "pattern": "^(?!/)(?!.*\\.\\.).+$",
      "description": "Relative entry path inside the plugin directory (required for js, ts, and wasm runtimes)."
    },
    "priority": {
      "type": "integer",
      "minimum": -1000,
      "maximum": 1000,
      "default": 0,
      "description": "Optional priority weight inside the plugin pipeline (higher runs earlier)."
    },
    "host_patterns": {
      "type": "array",
      "items": {
        "type": "string",
        "minLength": 1
      },
      "default": [],
      "description": "Domain match patterns (exact, *.example.com, or *)."
    },
    "capabilities": {
      "type": "array",
      "minItems": 1,
      "uniqueItems": true,
      "items": {
        "type": "string",
        "enum": [
          "capture",
          "resolve_url",
          "download_hooks",
          "transfer_executor",
          "subtitle_provider",
          "publish",
          "ui"
        ]
      },
      "description": "Declared lifecycle extension points implemented by this plugin."
    },
    "permissions": {
      "$ref": "#/$defs/permissions"
    },
    "capture": {
      "$ref": "#/$defs/capture_rule"
    },
    "settings_schema": {
      "type": "object",
      "description": "Optional JSON Schema Draft 2020-12 object describing configurable user settings rendered by ADM Desktop."
    },
    "license": {
      "type": "string",
      "minLength": 1,
      "maxLength": 128,
      "description": "SPDX License Expression (e.g. MIT, Apache-2.0, MIT OR Apache-2.0)."
    },
    "engines": {
      "type": "object",
      "additionalProperties": false,
      "properties": {
        "adm": {
          "type": "string",
          "minLength": 1,
          "description": "SemVer range of compatible ADM host versions (e.g. >=0.1.0)."
        }
      }
    },
    "wit_version": {
      "type": "string",
      "enum": [
        "0.1.0",
        "0.2.0"
      ],
      "description": "Target WIT package version for Wasm Component plugins."
    },
    "provides": {
      "type": "array",
      "items": {
        "type": "string",
        "minLength": 1
      },
      "uniqueItems": true,
      "default": [],
      "description": "Explicit extension point service names provided by this plugin (e.g. transfer.executor, subtitle.provider)."
    },
    "dependencies": {
      "type": "object",
      "additionalProperties": {
        "type": "string",
        "minLength": 1
      },
      "default": {},
      "description": "Required plugin dependencies mapped to SemVer constraint strings."
    },
    "optional_dependencies": {
      "type": "object",
      "additionalProperties": {
        "type": "string",
        "minLength": 1
      },
      "default": {},
      "description": "Optional plugin dependencies mapped to SemVer constraint strings."
    },
    "requires_tools": {
      "type": "array",
      "items": {
        "type": "string",
        "minLength": 1
      },
      "uniqueItems": true,
      "default": [],
      "description": "External CLI tools probed at runtime (e.g. yt-dlp, ffmpeg, bilibili-cli)."
    },
    "sidecar": {
      "type": "object",
      "additionalProperties": false,
      "required": [
        "command"
      ],
      "properties": {
        "command": {
          "type": "string",
          "minLength": 1
        },
        "args": {
          "type": "array",
          "items": {
            "type": "string"
          },
          "default": []
        },
        "env_allowlist": {
          "type": "array",
          "items": {
            "type": "string",
            "minLength": 1
          },
          "default": []
        }
      }
    },
    "integrity": {
      "type": "string",
      "minLength": 1,
      "description": "Optional SHA-256 package integrity digest."
    }
  },
  "allOf": [
    {
      "if": {
        "properties": {
          "runtime": {
            "enum": [
              "js",
              "ts",
              "wasm"
            ]
          }
        },
        "required": [
          "runtime"
        ]
      },
      "then": {
        "required": [
          "entry"
        ]
      }
    }
  ],
  "$defs": {
    "permissions": {
      "type": "object",
      "additionalProperties": false,
      "properties": {
        "network": {
          "type": "object",
          "additionalProperties": false,
          "required": [
            "domains"
          ],
          "properties": {
            "domains": {
              "type": "array",
              "items": {
                "type": "string",
                "minLength": 1
              },
              "uniqueItems": true
            }
          }
        },
        "fs": {
          "type": "object",
          "additionalProperties": false,
          "properties": {
            "plugin_data": {
              "type": "boolean",
              "default": false
            },
            "download_artifacts": {
              "type": "boolean",
              "default": false
            }
          }
        },
        "process": {
          "type": "object",
          "additionalProperties": false,
          "required": [
            "programs"
          ],
          "properties": {
            "programs": {
              "type": "array",
              "items": {
                "type": "string",
                "minLength": 1,
                "pattern": "^[A-Za-z0-9._-]+$"
              },
              "uniqueItems": true
            }
          }
        },
        "publish": {
          "type": "object",
          "additionalProperties": false,
          "required": [
            "platforms"
          ],
          "properties": {
            "platforms": {
              "type": "array",
              "items": {
                "type": "string",
                "minLength": 1
              },
              "uniqueItems": true
            }
          }
        }
      }
    },
    "active_media_scope": {
      "type": "object",
      "additionalProperties": false,
      "properties": {
        "container_selectors": {
          "type": "array",
          "items": {
            "type": "string",
            "minLength": 1
          },
          "default": []
        },
        "modal_selectors": {
          "type": "array",
          "items": {
            "type": "string",
            "minLength": 1
          },
          "default": []
        },
        "prefer_playing_video": {
          "type": "boolean",
          "default": true
        }
      }
    },
    "field_source": {
      "type": "object",
      "additionalProperties": false,
      "required": [
        "kind"
      ],
      "properties": {
        "kind": {
          "type": "string",
          "enum": [
            "dom",
            "global",
            "response_json",
            "url_param",
            "url_regex",
            "meta"
          ]
        },
        "scope": {
          "type": "string",
          "enum": [
            "active_media",
            "modal",
            "document"
          ],
          "default": "active_media"
        },
        "selectors": {
          "type": "array",
          "items": {
            "type": "string",
            "minLength": 1
          }
        },
        "attribute": {
          "type": "string",
          "minLength": 1
        },
        "path": {
          "type": "string",
          "minLength": 1
        },
        "url_decode": {
          "type": "boolean",
          "default": false
        },
        "parse_json": {
          "type": "boolean",
          "default": false
        },
        "url_patterns": {
          "type": "array",
          "items": {
            "type": "string",
            "minLength": 1
          }
        },
        "json_path": {
          "type": "string",
          "minLength": 1
        },
        "match_key_path": {
          "type": "string",
          "minLength": 1
        },
        "param": {
          "type": "string",
          "minLength": 1
        },
        "regex": {
          "type": "string",
          "minLength": 1
        },
        "group": {
          "type": "integer",
          "minimum": 0,
          "default": 1
        }
      }
    },
    "browser_action": {
      "type": "object",
      "additionalProperties": false,
      "required": [
        "hosts",
        "path"
      ],
      "properties": {
        "hosts": {
          "type": "array",
          "minItems": 1,
          "items": {
            "type": "string",
            "minLength": 1
          }
        },
        "path": {
          "type": "string",
          "pattern": "^\\^",
          "maxLength": 256
        },
        "label": {
          "type": "string",
          "maxLength": 64
        },
        "rewrite": {
          "type": "string",
          "pattern": "^/"
        },
        "container": {
          "type": "string"
        },
        "attribute": {
          "type": "string",
          "pattern": "^data-[a-z-]+$"
        },
        "attribute_pattern": {
          "type": "string",
          "maxLength": 128
        },
        "media_hosts": {
          "type": "array",
          "items": {
            "type": "string"
          }
        },
        "media_path": {
          "type": "string",
          "maxLength": 256
        },
        "local_video": {
          "type": "object",
          "additionalProperties": false,
          "required": [
            "path",
            "viewer",
            "filename"
          ],
          "properties": {
            "path": {
              "type": "string",
              "maxLength": 256
            },
            "viewer": {
              "type": "string"
            },
            "filename": {
              "type": "string",
              "pattern": "^[a-zA-Z0-9_-]{1,48}$"
            },
            "blob": {
              "type": "boolean"
            }
          }
        },
        "projection": {
          "type": "object",
          "additionalProperties": false,
          "required": [
            "root",
            "key",
            "fallback_key",
            "records",
            "identity",
            "fields"
          ],
          "properties": {
            "root": {
              "type": "string"
            },
            "key": {
              "type": "string"
            },
            "fallback_key": {
              "type": "string"
            },
            "records": {
              "type": "array",
              "items": {
                "type": "string"
              }
            },
            "identity": {
              "type": "string"
            },
            "fields": {
              "type": "object",
              "additionalProperties": {
                "type": "array",
                "items": {
                  "type": "string"
                }
              }
            }
          }
        }
      }
    },
    "capture_rule": {
      "type": "object",
      "additionalProperties": false,
      "properties": {
        "host_patterns": {
          "type": "array",
          "items": {
            "type": "string",
            "minLength": 1
          },
          "default": []
        },
        "title_selector": {
          "type": [
            "string",
            "null"
          ]
        },
        "active_media_scope": {
          "$ref": "#/$defs/active_media_scope"
        },
        "fields": {
          "type": "object",
          "additionalProperties": {
            "type": "array",
            "items": {
              "$ref": "#/$defs/field_source"
            }
          },
          "default": {}
        },
        "response_url_patterns": {
          "type": "array",
          "items": {
            "type": "string",
            "minLength": 1
          },
          "default": []
        },
        "media_json_paths": {
          "type": "array",
          "items": {
            "type": "string",
            "minLength": 1
          },
          "default": []
        },
        "browser_actions": {
          "type": "array",
          "maxItems": 32,
          "items": {
            "$ref": "#/$defs/browser_action"
          }
        },
        "media_regexes": {
          "type": "array",
          "items": {
            "type": "string",
            "minLength": 1
          },
          "default": []
        },
        "subtitle_url_patterns": {
          "type": "array",
          "items": {
            "type": "string",
            "minLength": 1
          },
          "default": []
        },
        "subtitle_json_paths": {
          "type": "array",
          "items": {
            "type": "string",
            "minLength": 1
          },
          "default": []
        },
        "subtitle_regexes": {
          "type": "array",
          "items": {
            "type": "string",
            "minLength": 1
          },
          "default": []
        },
        "subtitle_protocol": {
          "type": "string",
          "enum": [
            "generic",
            "youtube_timedtext",
            "bilibili_bcc"
          ],
          "default": "generic"
        }
      }
    }
  }
},
  "resolve_url.request.schema.json": {
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "$id": "https://adownloadmanager.ironside.rs/schemas/plugin/resolve_url.request.schema.json",
  "title": "on_resolve_url Request",
  "type": "object",
  "additionalProperties": false,
  "required": [
    "url",
    "host"
  ],
  "properties": {
    "url": {
      "type": "string",
      "minLength": 1
    },
    "host": {
      "type": "string",
      "minLength": 1
    },
    "headers": {
      "type": "object",
      "additionalProperties": {
        "type": "string"
      },
      "default": {}
    }
  }
},
  "resolve_url.response.schema.json": {
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "$id": "https://adownloadmanager.ironside.rs/schemas/plugin/resolve_url.response.schema.json",
  "title": "on_resolve_url Response",
  "type": "object",
  "additionalProperties": false,
  "required": [
    "download_url"
  ],
  "properties": {
    "download_url": {
      "type": "string",
      "minLength": 1
    },
    "filename": {
      "type": [
        "string",
        "null"
      ],
      "maxLength": 240
    },
    "headers": {
      "type": "object",
      "additionalProperties": {
        "type": "string"
      }
    },
    "category": {
      "type": [
        "string",
        "null"
      ],
      "maxLength": 120
    },
    "subdirectory": {
      "type": [
        "string",
        "null"
      ],
      "maxLength": 160
    },
    "metadata": {
      "type": "object",
      "additionalProperties": {
        "type": "string",
        "maxLength": 512
      }
    }
  }
}
};

export const MANIFEST_SCHEMA = PLUGIN_SCHEMAS["manifest.schema.json"];

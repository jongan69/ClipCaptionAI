export const contextTools = [
  {
    name: 'footage_search',
    description:
      'Search all active source files using episode/event context, filenames and indexed speech/scenes. Returns coverage and correction status. Labels do not establish who appears in every shot.',
    inputSchema: {
      type: 'object',
      additionalProperties: false,
      properties: {
        query: {type: 'string', maxLength: 500},
        offset: {type: 'integer', minimum: 0},
        corrections: {type: 'string', enum: ['all', 'open', 'resolved', 'stale']},
      },
    },
  },
  {
    name: 'footage_context_update',
    description:
      'Save editor-supplied episode/event context and an open or resolved correction. Requires current source identity and revision from footage_search. Never invent identity labels.',
    inputSchema: {
      type: 'object',
      additionalProperties: false,
      required: [
        'assetId',
        'identity',
        'revision',
        'episode',
        'event',
        'people',
        'tags',
        'notes',
        'correction',
        'status',
      ],
      properties: {
        assetId: {type: 'string'},
        identity: {type: 'string'},
        revision: {type: 'integer', minimum: 0},
        episode: {type: 'string', maxLength: 200},
        event: {type: 'string', maxLength: 200},
        people: {type: 'array', maxItems: 20, items: {type: 'string', maxLength: 100}},
        tags: {type: 'array', maxItems: 20, items: {type: 'string', maxLength: 100}},
        notes: {type: 'string', maxLength: 2000},
        correction: {type: 'string', maxLength: 2000},
        status: {type: 'string', enum: ['none', 'open', 'resolved']},
      },
    },
  },
];

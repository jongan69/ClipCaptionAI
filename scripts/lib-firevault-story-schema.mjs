export const querySchema = {
  type: 'object',
  additionalProperties: false,
  required: ['queries'],
  properties: {
    queries: {
      type: 'array',
      minItems: 1,
      maxItems: 6,
      items: {type: 'string', minLength: 1, maxLength: 200},
    },
  },
};
export function storySchema(keys) {
  return {
    type: 'object',
    additionalProperties: false,
    required: ['shots', 'gaps'],
    properties: {
      shots: {
        type: 'array',
        maxItems: 12,
        items: {
          type: 'object',
          additionalProperties: false,
          required: ['key', 'role', 'reason'],
          properties: {
            key: {type: 'string', enum: keys},
            role: {type: 'string', enum: ['hook', 'setup', 'progression', 'payoff', 'support']},
            reason: {type: 'string', minLength: 1, maxLength: 300},
          },
        },
      },
      gaps: {
        type: 'array',
        maxItems: 12,
        items: {
          type: 'string',
          minLength: 15,
          maxLength: 300,
          pattern: '^[A-Za-z][A-Za-z ,.:;!?()0-9-]* [A-Za-z ,.:;!?()0-9-]+$',
        },
      },
    },
  };
}

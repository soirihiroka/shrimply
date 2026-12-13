#ifndef SCENE_UNIFORMS
#define SCENE_UNIFORMS SceneUniforms
#endif

#ifndef SCENE_ARRAY_VIEW
#define SCENE_ARRAY_VIEW(type, value, member)
#define SCENE_ARRAY_AT(value, member, index) (value).member[index]
#endif
